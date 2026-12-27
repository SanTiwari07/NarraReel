use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path as AxumPath, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use narrareel_core::analyze::{analyze_script, spoken_char_count};
use narrareel_core::audio;
use narrareel_core::captions;
use narrareel_core::config;
use narrareel_core::duration;
use narrareel_core::emotion_refs;
use narrareel_core::error::NarraReelError;
use narrareel_core::models::{
    DurationEstimate, DurationPlan, ProgressEvent, ProjectConfig, ScriptWarning, VoiceSelection,
};
use narrareel_core::pipeline::{self, MakeResult, Workspace};
use narrareel_core::voices;
use narrareel_core::worker::SpeechBackend;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;
use tower::ServiceExt;
use tower_http::cors::{AllowHeaders, AllowMethods, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

pub const DEMO_MAX_WORDS: usize = 350;
pub const MAX_FONT_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_CLONE_UPLOAD_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_IMPORT_ZIP_BYTES: usize = 60 * 1024 * 1024;
pub const MAX_BACKGROUND_BYTES: usize = 2 * 1024 * 1024 * 1024;
const MAX_FINISHED_JOBS_IN_MEM: usize = 100;

const DOWNLOADABLE: &[&str] = &[
    "output.mp4",
    "output.webm",
    "output.mov",
    "voice.mp3",
    "voice.wav",
    "captions.srt",
    "captions.vtt",
    "captions.ass",
    "words.json",
    "project.narrareel.json",
];

const RERENDER_FILES: &[&str] = &[
    "voice.wav",
    "voice.mp3",
    "words.json",
    "project.json",
    "captions.srt",
    "captions.vtt",
];

fn sample_text_for_lang(lang: &str) -> &'static str {
    let base = lang.to_ascii_lowercase();
    let short = base.split('-').next().unwrap_or("en");
    match short {
        "hi" => "नमस्ते, यह मेरी आवाज़ का एक छोटा सा नमूना है।",
        "ta" => "ஒவ்வொரு சிறந்த காணொளியும் ஒரு எளிய யோசனையில் தொடங்குகிறது.",
        "ru" => "Каждое отличное видео начинается с простой идеи.",
        _ => "Every great video starts with a simple idea.",
    }
}

// ------------------------------------------------------------------ Error responses & JSON extractors

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub kind: String,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            kind: kind.into(),
            message: message.into(),
        }
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "HTTPError", msg)
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "HTTPError", msg)
    }

    pub fn unprocessable(kind: impl Into<String>, msg: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, kind, msg)
    }
}

impl From<NarraReelError> for ApiError {
    fn from(err: NarraReelError) -> Self {
        let status = StatusCode::from_u16(err.http_status()).unwrap_or(StatusCode::BAD_REQUEST);
        Self {
            status,
            kind: err.kind().to_string(),
            message: err.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({
                "error": self.message,
                "type": self.kind,
                "details": Value::Null,
            })),
        )
            .into_response()
    }
}

type ApiResult<T> = std::result::Result<T, ApiError>;

/// JSON extractor that returns structured NarraReel JSON errors instead of plain text.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> std::result::Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(val)) => Ok(ApiJson(val)),
            Err(rej) => {
                let status = match rej {
                    JsonRejection::JsonDataError(_) | JsonRejection::JsonSyntaxError(_) => {
                        StatusCode::UNPROCESSABLE_ENTITY
                    }
                    _ => rej.status(),
                };
                Err(ApiError::new(status, "ValidationError", rej.body_text()))
            }
        }
    }
}

/// Query extractor returning structured NarraReel JSON errors.
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> std::result::Result<Self, Self::Rejection> {
        match axum::extract::Query::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Query(val)) => Ok(ApiQuery(val)),
            Err(rej) => Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "ValidationError",
                match rej {
                    QueryRejection::FailedToDeserializeQueryString(e) => e.body_text(),
                    other => other.body_text(),
                },
            )),
        }
    }
}

/// RAII temp-file guard ensuring temp files are unlinked on early return, error, or disconnect.
struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(p: PathBuf) -> Self {
        Self(Some(p))
    }
    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

// ------------------------------------------------------------------ Job & Task Runner

struct JobRecord {
    id: String,
    kind: String,
    status: String, // queued | running | done | failed | cancelled
    events: Vec<ProgressEvent>,
    error: Option<String>,
    result: Option<Value>,
    created: f64,
    cancel: Arc<AtomicBool>,
    workspace: Option<Workspace>,
    notify: Arc<Notify>,
}

impl JobRecord {
    fn finished(&self) -> bool {
        matches!(self.status.as_str(), "done" | "failed" | "cancelled")
    }

    fn public(&self) -> Value {
        let last = self.events.last();
        json!({
            "id": self.id,
            "kind": self.kind,
            "status": self.status,
            "error": self.error,
            "fraction": last.map(|e| e.fraction).unwrap_or(0.0),
            "message": last.map(|e| e.message.as_str()).unwrap_or(""),
            "stage": last.map(|e| e.stage.as_str()),
            "result": self.result,
            "created": self.created,
        })
    }

    fn persist(&self) {
        if let Some(ref ws) = self.workspace {
            let _ = ws.write_json("job.json", &self.public());
        }
    }
}

pub(crate) type JobHandle = Arc<Mutex<JobRecord>>;

type TaskFn = Box<
    dyn FnOnce(&SpeechBackend, &(dyn Fn(ProgressEvent) + Sync), &Arc<AtomicBool>) -> narrareel_core::error::Result<Value>
        + Send,
>;

enum QueueItem {
    Video {
        handle: JobHandle,
        project: Box<ProjectConfig>,
        ws: Workspace,
        reuse_audio: bool,
    },
    Task {
        handle: JobHandle,
        func: TaskFn,
    },
}

pub struct JobRunner {
    jobs_base: Option<PathBuf>,
    jobs: Arc<Mutex<HashMap<String, JobHandle>>>,
    tx: Mutex<Option<mpsc::Sender<QueueItem>>>,
    worker_thread: Mutex<Option<thread::JoinHandle<()>>>,
}

impl JobRunner {
    pub fn new(jobs_base: Option<PathBuf>, backend: Arc<SpeechBackend>) -> Self {
        let (tx, rx) = mpsc::channel::<QueueItem>();
        let jobs: Arc<Mutex<HashMap<String, JobHandle>>> = Arc::new(Mutex::new(HashMap::new()));
        let jobs_for_evict = Arc::clone(&jobs);

        let handle = thread::Builder::new()
            .name("narrareel-jobs".to_string())
            .spawn(move || {
                while let Ok(item) = rx.recv() {
                    let job_handle = match &item {
                        QueueItem::Video { handle, .. } | QueueItem::Task { handle, .. } => {
                            Arc::clone(handle)
                        }
                    };
                    let cancel_flag = {
                        let Ok(mut rec) = job_handle.lock() else {
                            continue;
                        };
                        if rec.cancel.load(Ordering::Relaxed) {
                            finish_job(
                                &mut rec,
                                "cancelled",
                                Some("Cancelled before it started.".into()),
                                None,
                            );
                            continue;
                        }
                        rec.status = "running".to_string();
                        rec.persist();
                        rec.notify.notify_waiters();
                        Arc::clone(&rec.cancel)
                    };

                    let handle_for_cb = Arc::clone(&job_handle);
                    let progress_cb = move |ev: ProgressEvent| {
                        if let Ok(mut rec) = handle_for_cb.lock() {
                            rec.events.push(ev);
                            rec.notify.notify_waiters();
                        }
                    };

                    // Catch panics so a single job crash NEVER kills the worker thread or hangs SSE.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match item {
                        QueueItem::Video {
                            project,
                            ws,
                            reuse_audio,
                            ..
                        } => pipeline::make_video(
                            &project,
                            &ws,
                            &backend,
                            Some(&progress_cb),
                            Some(&cancel_flag),
                            reuse_audio,
                        )
                        .map(|r| result_summary(&r)),
                        QueueItem::Task { func, .. } => func(&backend, &progress_cb, &cancel_flag),
                    }));

                    if let Ok(mut rec) = job_handle.lock() {
                        match outcome {
                            Ok(Ok(summary)) => finish_job(&mut rec, "done", None, Some(summary)),
                            Ok(Err(NarraReelError::Cancelled)) => {
                                finish_job(&mut rec, "cancelled", Some("Cancelled.".into()), None);
                            }
                            Ok(Err(err)) => {
                                finish_job(&mut rec, "failed", Some(err.to_string()), None);
                            }
                            Err(payload) => {
                                let msg = payload
                                    .downcast_ref::<&str>()
                                    .copied()
                                    .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
                                    .unwrap_or("internal panic");
                                finish_job(
                                    &mut rec,
                                    "failed",
                                    Some(format!("Unexpected error: {msg}")),
                                    None,
                                );
                            }
                        }
                    }

                    evict_old_finished_jobs(&jobs_for_evict);
                }
            })
            .expect("spawn job worker thread");

        Self {
            jobs_base,
            jobs,
            tx: Mutex::new(Some(tx)),
            worker_thread: Mutex::new(Some(handle)),
        }
    }

    pub fn submit_video(&self, project: ProjectConfig, reuse_from: Option<&str>) -> ApiResult<String> {
        // Validate reuse_from and queue availability BEFORE creating a workspace directory.
        let src_dir = if let Some(prev_id) = reuse_from {
            let src = self.workspace_for(prev_id).ok_or_else(|| {
                ApiError::from(NarraReelError::Script(
                    "The narration of that video is no longer available. Generate it again.".into(),
                ))
            })?;
            if !src.join("voice.wav").is_file() {
                return Err(ApiError::from(NarraReelError::Script(
                    "The narration of that video is no longer available. Generate it again.".into(),
                )));
            }
            Some(src)
        } else {
            None
        };

        let tx_guard = self.tx.lock().map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ServerError",
                "Job queue lock error.",
            )
        })?;
        let Some(ref sender) = *tx_guard else {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "ServerError",
                "Server is shutting down.",
            ));
        };

        let ws = Workspace::create(self.jobs_base.clone())?;
        let setup_res = (|| -> std::io::Result<bool> {
            let mut reuse_audio = false;
            if let Some(ref src) = src_dir {
                for name in RERENDER_FILES {
                    let src_f = src.join(name);
                    if src_f.is_file() {
                        fs::copy(&src_f, ws.file(name))?;
                    }
                }
                reuse_audio = true;
            }
            ws.write_json("project.input.json", &project)
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            Ok(reuse_audio)
        })();
        let reuse_audio = match setup_res {
            Ok(flag) => flag,
            Err(err) => {
                let _ = fs::remove_dir_all(&ws.path);
                return Err(ApiError::from(NarraReelError::Io(err)));
            }
        };

        let id = ws.id();
        let created = now_unix_secs();
        let rec = JobRecord {
            id: id.clone(),
            kind: "video".to_string(),
            status: "queued".to_string(),
            events: Vec::new(),
            error: None,
            result: None,
            created,
            cancel: Arc::new(AtomicBool::new(false)),
            workspace: Some(ws.clone()),
            notify: Arc::new(Notify::new()),
        };
        rec.persist();
        let handle = Arc::new(Mutex::new(rec));
        if let Ok(mut map) = self.jobs.lock() {
            map.insert(id.clone(), Arc::clone(&handle));
        }
        if sender
            .send(QueueItem::Video {
                handle,
                project: Box::new(project),
                ws: ws.clone(),
                reuse_audio,
            })
            .is_err()
        {
            if let Ok(mut map) = self.jobs.lock() {
                map.remove(&id);
            }
            let _ = fs::remove_dir_all(&ws.path);
            return Err(ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ServerError",
                "Job worker stopped.",
            ));
        }
        Ok(id)
    }

    pub fn submit_task(&self, kind: &str, func: TaskFn) -> ApiResult<String> {
        let tx_guard = self.tx.lock().map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ServerError",
                "Job queue lock error.",
            )
        })?;
        let Some(ref sender) = *tx_guard else {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "ServerError",
                "Server is shutting down.",
            ));
        };
        let ms = (now_unix_secs() * 1000.0) as u64;
        let nonce = &Uuid::new_v4().simple().to_string()[..4];
        let id = format!("{kind}-{ms:x}-{nonce}");
        let rec = JobRecord {
            id: id.clone(),
            kind: kind.to_string(),
            status: "queued".to_string(),
            events: Vec::new(),
            error: None,
            result: None,
            created: now_unix_secs(),
            cancel: Arc::new(AtomicBool::new(false)),
            workspace: None,
            notify: Arc::new(Notify::new()),
        };
        let handle = Arc::new(Mutex::new(rec));
        if let Ok(mut map) = self.jobs.lock() {
            map.insert(id.clone(), Arc::clone(&handle));
        }
        if sender.send(QueueItem::Task { handle, func }).is_err() {
            if let Ok(mut map) = self.jobs.lock() {
                map.remove(&id);
            }
            return Err(ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ServerError",
                "Job worker stopped.",
            ));
        }
        Ok(id)
    }

    pub(crate) fn get(&self, id: &str) -> Option<JobHandle> {
        self.jobs.lock().ok()?.get(id).cloned()
    }

    pub fn cancel(&self, id: &str) -> Option<bool> {
        let handle = self.get(id)?;
        let rec = handle.lock().ok()?;
        if rec.finished() {
            return Some(false);
        }
        rec.cancel.store(true, Ordering::Relaxed);
        Some(true)
    }

    pub fn workspace_for(&self, job_id: &str) -> Option<PathBuf> {
        // Strict single-component job_id validation (blocks ".", "..", "/", "\\").
        if job_id.is_empty()
            || !job_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return None;
        }
        if let Some(handle) = self.get(job_id) {
            if let Ok(rec) = handle.lock() {
                if let Some(ref ws) = rec.workspace {
                    return Some(ws.path.clone());
                }
            }
        }
        let base = self.jobs_base.clone().unwrap_or_else(config::jobs_dir);
        let p = base.join(job_id);
        let (Ok(canon_p), Ok(canon_b)) = (p.canonicalize(), base.canonicalize()) else {
            return None;
        };
        if canon_p.is_dir() && canon_p != canon_b && canon_p.starts_with(&canon_b) {
            Some(canon_p)
        } else {
            None
        }
    }

    pub fn recent(&self, limit: usize) -> Vec<Value> {
        let mut seen: HashMap<String, Value> = HashMap::new();
        if let Ok(map) = self.jobs.lock() {
            for (id, h) in map.iter() {
                if let Ok(rec) = h.lock() {
                    if rec.kind == "video" {
                        seen.insert(id.clone(), rec.public());
                    }
                }
            }
        }
        let folders = pipeline::list_jobs(self.jobs_base.as_deref());
        let cutoff = if limit > 0 && limit <= folders.len() {
            folders[limit - 1]
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.chars().take(17).collect::<String>())
                .unwrap_or_default()
        } else {
            String::new()
        };
        for folder in folders {
            let Some(name) = folder.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let prefix: String = name.chars().take(17).collect();
            if !cutoff.is_empty() && prefix < cutoff {
                break;
            }
            if seen.contains_key(name) {
                continue;
            }
            let meta = folder.join("job.json");
            if let Ok(raw) = fs::read_to_string(&meta) {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    seen.insert(name.to_string(), val);
                }
            }
        }
        let mut items: Vec<Value> = seen.into_values().collect();
        items.sort_by(|a, b| {
            let ca = a.get("created").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let cb = b.get("created").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let ia = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let ib = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            cb.total_cmp(&ca).then_with(|| ib.cmp(ia))
        });
        items.truncate(limit);
        items
    }

    pub fn shutdown(&self) {
        if let Ok(map) = self.jobs.lock() {
            for h in map.values() {
                if let Ok(rec) = h.lock() {
                    if !rec.finished() {
                        rec.cancel.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        if let Ok(mut tx) = self.tx.lock() {
            *tx = None;
        }
        if let Ok(mut guard) = self.worker_thread.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for JobRunner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn now_unix_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn evict_old_finished_jobs(jobs: &Arc<Mutex<HashMap<String, JobHandle>>>) {
    let Ok(mut map) = jobs.lock() else {
        return;
    };
    let mut finished: Vec<(String, f64)> = map
        .iter()
        .filter_map(|(id, h)| {
            let rec = h.lock().ok()?;
            if rec.finished() {
                Some((id.clone(), rec.created))
            } else {
                None
            }
        })
        .collect();
    if finished.len() <= MAX_FINISHED_JOBS_IN_MEM {
        return;
    }
    finished.sort_by(|a, b| a.1.total_cmp(&b.1));
    let drop_n = finished.len() - MAX_FINISHED_JOBS_IN_MEM;
    for (id, _) in finished.into_iter().take(drop_n) {
        map.remove(&id);
    }
}

fn finish_job(rec: &mut JobRecord, status: &str, error: Option<String>, result: Option<Value>) {
    rec.status = status.to_string();
    rec.error = error.clone();
    if result.is_some() {
        rec.result = result;
    }
    let stage = if status == "done" { "done" } else { "error" };
    let frac = if status == "done" {
        1.0
    } else {
        rec.events.last().map(|e| e.fraction).unwrap_or(0.0)
    };
    let msg = if status == "done" {
        "Done".to_string()
    } else {
        error.unwrap_or_else(|| status.to_string())
    };
    let mut detail = HashMap::new();
    detail.insert("status".to_string(), Value::String(status.to_string()));
    rec.events.push(ProgressEvent {
        stage: stage.to_string(),
        fraction: frac,
        message: msg,
        detail,
    });
    rec.persist();
    rec.notify.notify_waiters();
}

fn result_summary(res: &MakeResult) -> Value {
    let mut files = serde_json::Map::new();
    let add = |m: &mut serde_json::Map<String, Value>, k: &str, p: &Path| {
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            m.insert(k.to_string(), Value::String(name.to_string()));
        }
    };
    if let Some(ref v) = res.video {
        add(&mut files, "video", v);
    }
    add(&mut files, "audio_wav", &res.audio_wav);
    add(&mut files, "audio_mp3", &res.audio_mp3);
    add(&mut files, "captions_srt", &res.captions_srt);
    add(&mut files, "captions_vtt", &res.captions_vtt);
    if let Some(ref a) = res.captions_ass {
        add(&mut files, "captions_ass", a);
    }
    add(&mut files, "words_json", &res.words_json);
    add(&mut files, "project", &res.project_file);

    json!({
        "files": files,
        "duration": res.duration,
        "target_seconds": res.target_seconds,
        "target_met": res.target_met,
        "note": res.note,
        "warnings": res.warnings,
    })
}

// ------------------------------------------------------------------ App state & config

#[derive(Clone, Default)]
pub struct ServerOptions {
    pub dev: bool,
    pub demo: bool,
    pub token: Option<String>,
    pub static_dir: Option<PathBuf>,
    pub jobs_base: Option<PathBuf>,
}

#[derive(Clone)]
pub struct AppState {
    pub backend: Arc<SpeechBackend>,
    pub runner: Arc<JobRunner>,
    pub demo: bool,
    token_digest: Option<[u8; 32]>,
    pub static_dir: PathBuf,
    private_engines: HashSet<&'static str>,
}

impl AppState {
    fn exclude_list(&self) -> Vec<&'static str> {
        self.private_engines.iter().copied().collect()
    }

    fn check_voice_engine(&self, engine: &str) -> ApiResult<()> {
        if self.private_engines.contains(engine) {
            return Err(ApiError::forbidden(
                "This voice engine is disabled in the public demo.",
            ));
        }
        Ok(())
    }

    fn check_demo_length(&self, script: &str) -> ApiResult<()> {
        if self.demo && analyze_script(script).word_count > DEMO_MAX_WORDS {
            return Err(ApiError::from(NarraReelError::Script(format!(
                "The public demo is limited to {DEMO_MAX_WORDS} words (about two minutes). Install NarraReel on your computer for longer scripts."
            ))));
        }
        Ok(())
    }

    fn check_background(&self, project: &ProjectConfig) -> ApiResult<()> {
        let bg = &project.background;
        if bg.kind == "image" || bg.kind == "video" {
            let Some(ref p_str) = bg.path else {
                return Err(ApiError::from(NarraReelError::Script(format!(
                    "Choose a {} file for the background.",
                    bg.kind
                ))));
            };
            let uploads = config::uploads_dir();
            if !config::is_subpath(Path::new(p_str), &uploads) {
                return Err(ApiError::from(NarraReelError::Script(
                    "Upload the background file again; it is not available to the server.".into(),
                )));
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ Request/Response DTOs

#[derive(Serialize)]
struct HealthResponse {
    version: String,
    ffmpeg: bool,
    ffmpeg_version: Option<String>,
    libass: bool,
    align_available: bool,
    auth_required: bool,
    demo: bool,
}

#[derive(Deserialize)]
struct VoicesQuery {
    engine: Option<String>,
    language: Option<String>,
}

#[derive(Deserialize)]
struct FontsQuery {
    tag: Option<String>,
}

#[derive(Deserialize)]
struct FontPreviewQuery {
    #[serde(default = "default_preview_text")]
    text: String,
}

fn default_preview_text() -> String {
    "THIS IS YOUR CAPTION".to_string()
}

#[derive(Deserialize)]
struct FoldersQuery {
    path: Option<String>,
}

#[derive(Deserialize)]
struct ModelFolderRequest {
    path: String,
}

#[derive(Deserialize)]
struct QwenTranscriptRequest {
    digest: String,
    text: String,
}

#[derive(Deserialize)]
struct AnalyzeRequest {
    text: String,
    #[serde(default)]
    voice: Option<String>,
}

#[derive(Serialize)]
struct SentenceInfo {
    idx: usize,
    text: String,
    words: usize,
    seconds: f64,
    paragraph_idx: usize,
}

#[derive(Serialize)]
struct AnalyzeResponse {
    word_count: usize,
    char_count: usize,
    sentence_count: usize,
    paragraph_count: usize,
    language_hint: String,
    warnings: Vec<ScriptWarning>,
    sentences: Vec<SentenceInfo>,
    estimate: DurationEstimate,
    cps: f64,
    director_tags: usize,
}

#[derive(Deserialize)]
struct PlanRequest {
    text: String,
    #[serde(default)]
    voice: Option<String>,
    #[serde(default)]
    target_seconds: Option<f64>,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Serialize)]
struct PlanResponse {
    plan: DurationPlan,
    cps: f64,
}

#[derive(Deserialize)]
struct ParseDurationRequest {
    text: String,
}

#[derive(Serialize)]
struct ParseDurationResponse {
    seconds: f64,
    formatted: String,
}

#[derive(Deserialize)]
struct VoicePreviewRequest {
    text: String,
    voice: VoiceSelection,
}

#[derive(Deserialize)]
struct FramePreviewRequest {
    project: ProjectConfig,
    #[serde(default)]
    at: Option<f64>,
    #[serde(default)]
    word_index: Option<usize>,
}

#[derive(Deserialize)]
struct JobRequest {
    project: ProjectConfig,
}

#[derive(Deserialize)]
struct RecentJobsQuery {
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct FileDownloadQuery {
    #[serde(default)]
    download: Option<String>,
}

impl FileDownloadQuery {
    fn is_download(&self) -> bool {
        matches!(
            self.download
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("1" | "true" | "yes" | "on")
        )
    }
}

#[derive(Deserialize)]
struct ValidateProjectRequest {
    project: Value,
}

#[derive(Deserialize)]
struct StylePresetRequest {
    name: String,
    #[serde(default = "default_bold_pop")]
    preset: String,
    #[serde(default)]
    overrides: HashMap<String, Value>,
    #[serde(default)]
    font: Option<String>,
}

fn default_bold_pop() -> String {
    "bold-pop".to_string()
}

// ------------------------------------------------------------------ Auth, Demo & Helpers

async fn auth_and_demo_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();

    // Always run token authentication BEFORE demo checks (matches Starlette middleware order).
    if let Some(ref expected) = state.token_digest {
        if path.starts_with("/api/") && path != "/api/health" && method != Method::OPTIONS {
            let from_header = req
                .headers()
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| {
                    if s.len() >= 7 && s[..7].eq_ignore_ascii_case("bearer ") {
                        let tok = s[7..].trim();
                        if tok.is_empty() {
                            None
                        } else {
                            Some(tok.to_string())
                        }
                    } else {
                        None
                    }
                });
            let from_query = req.uri().query().and_then(|q| {
                q.split('&').find_map(|pair| {
                    let (k, v) = pair.split_once('=')?;
                    if k == "token" && !v.is_empty() {
                        Some(percent_decode(v))
                    } else {
                        None
                    }
                })
            });
            let supplied = from_header.or(from_query);
            let ok = supplied
                .as_deref()
                .map(|s| bool::from(Sha256::digest(s.as_bytes())[..].ct_eq(expected)))
                .unwrap_or(false);
            if !ok {
                return ApiError::new(
                    StatusCode::UNAUTHORIZED,
                    "Unauthorized",
                    "A valid access token is required.",
                )
                .into_response();
            }
        }
    }

    if state.demo {
        let mut_blocked = method != Method::GET
            && method != Method::OPTIONS
            && (path.starts_with("/api/fonts")
                || path.starts_with("/api/backgrounds")
                || path.starts_with("/api/voices/clone")
                || path.starts_with("/api/voices/custom")
                || path.starts_with("/api/engines/")
                || path.starts_with("/api/presets/styles")
                || path.starts_with("/api/storage"));
        let read_blocked = path.starts_with("/api/storage/folders")
            || path.starts_with("/api/voices/custom");
        if mut_blocked || read_blocked {
            return ApiError::new(
                StatusCode::FORBIDDEN,
                "DemoLimit",
                "This is the public demo, so uploads, cloning and downloads of models are turned off. Install NarraReel on your computer to use them.",
            )
            .into_response();
        }
    }

    next.run(req).await
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn rfc5987_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn content_disposition_attachment(filename: &str) -> HeaderValue {
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && !matches!(c, '"' | '\\' | ';') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let fallback = if ascii.trim_matches('_').is_empty() {
        "download".to_string()
    } else {
        ascii
    };
    let encoded = rfc5987_encode(filename);
    let val = format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}");
    HeaderValue::from_str(&val)
        .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"download\""))
}

async fn serve_file_with_range(
    path: &Path,
    mime: &str,
    req: Request,
    disposition: Option<HeaderValue>,
) -> ApiResult<Response> {
    let mut resp = ServeFile::new(path)
        .oneshot(req)
        .await
        .unwrap_or_else(|e| match e {})
        .into_response();
    if let Ok(ct) = HeaderValue::from_str(mime) {
        resp.headers_mut().insert(header::CONTENT_TYPE, ct);
    }
    if let Some(disp) = disposition {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, disp);
    }
    Ok(resp)
}

async fn read_multipart_limited(
    field: &mut axum::extract::multipart::Field<'_>,
    limit: usize,
    too_large_msg: &str,
) -> ApiResult<Vec<u8>> {
    let mut buf = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        if buf.len().saturating_add(chunk.len()) > limit {
            return Err(ApiError::from(NarraReelError::Script(
                too_large_msg.to_string(),
            )));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn has_valid_image_magic(head: &[u8], ext: &str) -> bool {
    match ext {
        ".png" => head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        ".jpg" | ".jpeg" => head.len() >= 3 && head[0] == 0xFF && head[1] == 0xD8 && head[2] == 0xFF,
        ".webp" => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP",
        ".bmp" => head.len() >= 2 && &head[0..2] == b"BM",
        _ => false,
    }
}

// ------------------------------------------------------------------ System, Engines & Storage routes

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let backend = Arc::clone(&state.backend);
    let demo = state.demo;
    let auth_required = state.token_digest.is_some();
    let resp = tokio::task::spawn_blocking(move || {
        let have = audio::ffmpeg_available();
        HealthResponse {
            version: narrareel_core::VERSION.to_string(),
            ffmpeg: have,
            ffmpeg_version: if have { audio::ffmpeg_version().ok() } else { None },
            libass: if have { audio::has_libass() } else { false },
            align_available: backend.align_available(false),
            auth_required,
            demo,
        }
    })
    .await
    .unwrap_or(HealthResponse {
        version: narrareel_core::VERSION.to_string(),
        ffmpeg: false,
        ffmpeg_version: None,
        libass: false,
        align_available: false,
        auth_required,
        demo,
    });
    Json(resp)
}

async fn list_engines(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let backend = Arc::clone(&state.backend);
    let exclude = state.exclude_list();
    let infos = tokio::task::spawn_blocking(move || backend.engines(&exclude))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(serde_json::to_value(infos).unwrap_or(json!([]))))
}

async fn prepare_engine_route(
    State(state): State<AppState>,
    AxumPath(engine_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    state.check_voice_engine(&engine_id)?;
    let eid = engine_id.clone();
    let task_id = state.runner.submit_task(
        "prepare",
        Box::new(move |backend, progress, cancel| {
            if cancel.load(Ordering::Relaxed) {
                return Err(NarraReelError::Cancelled);
            }
            backend.call_op_progress(
                json!({"op": "engine_prepare", "engine_id": eid}),
                |fraction, message| {
                    progress(ProgressEvent {
                        stage: "prepare".to_string(),
                        fraction,
                        message,
                        detail: HashMap::new(),
                    });
                },
            )
        }),
    )?;
    Ok(Json(json!({"task_id": task_id})))
}

async fn install_engine_route(
    State(state): State<AppState>,
    AxumPath(engine_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    state.check_voice_engine(&engine_id)?;
    let eid = engine_id.clone();
    let task_id = state.runner.submit_task(
        "install",
        Box::new(move |backend, progress, cancel| {
            if cancel.load(Ordering::Relaxed) {
                return Err(NarraReelError::Cancelled);
            }
            backend.call_op_progress(
                json!({"op": "engine_install", "engine_id": eid}),
                |fraction, message| {
                    progress(ProgressEvent {
                        stage: "prepare".to_string(),
                        fraction,
                        message,
                        detail: HashMap::new(),
                    });
                },
            )
        }),
    )?;
    Ok(Json(json!({"task_id": task_id})))
}

async fn storage_info_route(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let backend = Arc::clone(&state.backend);
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "storage_info"}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)))
}

async fn storage_folders_route(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<FoldersQuery>,
) -> ApiResult<Json<Value>> {
    let backend = Arc::clone(&state.backend);
    let path = q.path;
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "storage_folders", "path": path}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)))
}

async fn storage_keep_route(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let backend = Arc::clone(&state.backend);
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "storage_keep"}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)))
}

async fn storage_set_route(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<ModelFolderRequest>,
) -> ApiResult<Json<Value>> {
    let trimmed = req.path.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return Err(ApiError::unprocessable(
            "ValidationError",
            "path must be 1 to 1024 characters.",
        ));
    }
    let path_owned = trimmed.to_string();
    // Fail fast on invalid/read-only path before queuing task.
    let backend = Arc::clone(&state.backend);
    let check_path = path_owned.clone();
    tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "storage_check", "path": check_path}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;

    let task_id = state.runner.submit_task(
        "storage",
        Box::new(move |backend, progress, cancel| {
            if cancel.load(Ordering::Relaxed) {
                return Err(NarraReelError::Cancelled);
            }
            backend.call_op_progress(
                json!({"op": "storage_set", "path": path_owned}),
                |fraction, message| {
                    progress(ProgressEvent {
                        stage: "prepare".to_string(),
                        fraction,
                        message,
                        detail: HashMap::new(),
                    });
                },
            )
        }),
    )?;
    Ok(Json(json!({"task_id": task_id})))
}

// ------------------------------------------------------------------ Voices & Cloning routes

async fn list_voices(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<VoicesQuery>,
) -> ApiResult<Json<Value>> {
    if let Some(ref eng) = q.engine {
        state.check_voice_engine(eng)?;
    }
    let backend = Arc::clone(&state.backend);
    let engine = q.engine.clone();
    let language = q.language.clone();
    let demo = state.demo;
    let exclude = state.exclude_list();
    let found = tokio::task::spawn_blocking(move || {
        backend.voices(engine.as_deref(), language.as_deref(), &exclude)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    let out: Vec<Value> = found
        .into_iter()
        .filter(|v| !(demo && v.custom))
        .map(|v| {
            let vr = v.voice_ref();
            let mut val = serde_json::to_value(&v).unwrap_or(json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("ref".to_string(), Value::String(vr));
            }
            val
        })
        .collect();
    Ok(Json(Value::Array(out)))
}

async fn voice_sample(
    State(state): State<AppState>,
    AxumPath((engine, voice_id)): AxumPath<(String, String)>,
    req: Request,
) -> ApiResult<Response> {
    state.check_voice_engine(&engine)?;
    let backend = Arc::clone(&state.backend);
    let mp3_path = tokio::task::spawn_blocking(move || -> narrareel_core::error::Result<PathBuf> {
        let sel = VoiceSelection {
            engine: engine.clone(),
            voice_id: voice_id.clone(),
            ..VoiceSelection::default()
        };
        let meta = backend.voice_meta(&sel)?;
        let text = sample_text_for_lang(&meta.language);
        let cache = config::cache_dir().join("voice_samples");
        fs::create_dir_all(&cache)?;
        let mut h = Sha256::new();
        h.update(
            json!([engine, meta.engine_version, meta.voice_key, text])
                .to_string()
                .as_bytes(),
        );
        let key = format!("{:x}", h.finalize());
        let mp3 = cache.join(format!("{key}.mp3"));
        if !mp3.is_file() {
            let audio_buf = pipeline::preview_audio(text, &sel, 1, &backend)?;
            let nonce = Uuid::new_v4().simple().to_string();
            let tmp_wav = cache.join(format!(".tmp-{nonce}.wav"));
            let tmp_mp3 = cache.join(format!(".tmp-{nonce}.mp3"));
            let _wav_guard = TempFileGuard::new(tmp_wav.clone());
            let mut mp3_guard = TempFileGuard::new(tmp_mp3.clone());
            audio::write_wav(&tmp_wav, &audio_buf, audio::SAMPLE_RATE)?;
            audio::encode_mp3(&tmp_wav, &tmp_mp3, "128k")?;
            if !mp3.is_file() && fs::rename(&tmp_mp3, &mp3).is_ok() {
                mp3_guard.disarm();
            }
        }
        Ok(mp3)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    serve_file_with_range(&mp3_path, "audio/mpeg", req, None).await
}

async fn guided_text() -> Json<Value> {
    Json(json!({
        "energetic": voices::GUIDED_ENERGETIC,
        "calm": voices::GUIDED_CALM,
        "hindi": voices::GUIDED_HINDI,
        "consent": voices::CONSENT_TEXT,
    }))
}

async fn clone_check_route(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let data = read_multipart_limited(
            &mut field,
            MAX_CLONE_UPLOAD_BYTES,
            "That recording is larger than 25 MB.",
        )
        .await?;
        let backend = Arc::clone(&state.backend);
        let (header, _) = tokio::task::spawn_blocking(move || {
            backend.call_op(
                json!({"op": "clone_check", "bin_bytes": data.len()}),
                Some(&data),
            )
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
        return Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)));
    }
    Err(ApiError::unprocessable("ValidationError", "Missing recording file."))
}

async fn clone_voice_route(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut name: Option<String> = None;
    let mut consent = false;
    let mut language = "en".to_string();

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        match field.name() {
            Some("file") => {
                file_bytes = Some(
                    read_multipart_limited(
                        &mut field,
                        MAX_CLONE_UPLOAD_BYTES,
                        "That recording is larger than 25 MB.",
                    )
                    .await?,
                );
            }
            Some("name") => {
                name = field.text().await.ok();
            }
            Some("consent") => {
                if let Ok(v) = field.text().await {
                    consent = matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on");
                }
            }
            Some("language") => {
                if let Ok(v) = field.text().await {
                    if !v.trim().is_empty() {
                        language = v.trim().to_string();
                    }
                }
            }
            _ => {}
        }
    }
    let data = file_bytes
        .ok_or_else(|| ApiError::unprocessable("ValidationError", "Missing recording file."))?;
    let name_val = name
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::unprocessable("ValidationError", "Missing voice name."))?;

    let backend = Arc::clone(&state.backend);
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(
            json!({
                "op": "clone_create",
                "name": name_val,
                "consent": consent,
                "language": language,
                "bin_bytes": data.len(),
            }),
            Some(&data),
        )
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)))
}

async fn custom_voices() -> ApiResult<Json<Vec<voices::VoiceProfile>>> {
    let profiles = tokio::task::spawn_blocking(voices::list_profiles)
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))?;
    Ok(Json(profiles))
}

async fn personal_models_route(
    State(state): State<AppState>,
    AxumPath(voice_id): AxumPath<String>,
) -> ApiResult<Response> {
    let _ = voices::profile_dir(&voice_id)?;
    let backend = Arc::clone(&state.backend);
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "personal_models", "voice_id": voice_id}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    let body = header.get("data").cloned().unwrap_or(Value::Null);
    Ok((
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(body),
    )
        .into_response())
}

async fn save_transcript_route(
    State(state): State<AppState>,
    AxumPath(voice_id): AxumPath<String>,
    ApiJson(req): ApiJson<QwenTranscriptRequest>,
) -> ApiResult<Json<Value>> {
    let _ = voices::profile_dir(&voice_id)?;
    let valid_digest = req.digest.len() == 64
        && req
            .digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !valid_digest || req.text.chars().count() > 2000 {
        return Err(ApiError::unprocessable(
            "ValidationError",
            "Invalid transcript digest or text length.",
        ));
    }
    let backend = Arc::clone(&state.backend);
    let (header, _) = tokio::task::spawn_blocking(move || {
        backend.call_op(
            json!({
                "op": "save_transcript",
                "voice_id": voice_id,
                "digest": req.digest,
                "text": req.text,
            }),
            None,
        )
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(header.get("data").cloned().unwrap_or(json!({"saved": true}))))
}

async fn delete_custom_voice(
    State(state): State<AppState>,
    AxumPath(voice_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    let backend = Arc::clone(&state.backend);
    tokio::task::spawn_blocking(move || -> narrareel_core::error::Result<()> {
        let dir = voices::profile_dir(&voice_id)?;
        let _ = voices::get_profile(&voice_id)?;
        backend.shutdown_and_run(|| {
            if dir.is_dir() {
                fs::remove_dir_all(&dir)?;
            }
            Ok(())
        })
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(json!({"deleted": true})))
}

async fn custom_voice_reference(
    AxumPath(voice_id): AxumPath<String>,
    req: Request,
) -> ApiResult<Response> {
    let path = tokio::task::spawn_blocking(move || -> ApiResult<PathBuf> {
        let _ = voices::get_profile(&voice_id)?;
        let p = voices::profile_dir(&voice_id)?.join("reference.mp3");
        if !p.is_file() {
            return Err(ApiError::not_found(
                "No recording is stored for that voice.",
            ));
        }
        Ok(p)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    serve_file_with_range(&path, "audio/mpeg", req, None).await
}

async fn export_custom_voice_route(
    State(state): State<AppState>,
    AxumPath(voice_id): AxumPath<String>,
) -> ApiResult<Response> {
    let _ = voices::profile_dir(&voice_id)?;
    let backend = Arc::clone(&state.backend);
    let vid = voice_id.clone();
    let (_, zip_bytes) = tokio::task::spawn_blocking(move || {
        backend.call_op(json!({"op": "export_voice", "voice_id": vid}), None)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    let disp = content_disposition_attachment(&format!("{voice_id}.narrareel-voice.zip"));
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("application/zip")),
            (header::CONTENT_DISPOSITION, disp),
        ],
        zip_bytes,
    )
        .into_response())
}

async fn import_custom_voice_route(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let data = read_multipart_limited(
            &mut field,
            MAX_IMPORT_ZIP_BYTES,
            "That voice archive is larger than 60 MB.",
        )
        .await?;
        let backend = Arc::clone(&state.backend);
        let (header, _) = tokio::task::spawn_blocking(move || {
            backend.call_op(
                json!({"op": "import_voice", "bin_bytes": data.len()}),
                Some(&data),
            )
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
        return Ok(Json(header.get("data").cloned().unwrap_or(Value::Null)));
    }
    Err(ApiError::unprocessable("ValidationError", "Missing voice archive."))
}

async fn list_emotion_refs() -> ApiResult<Json<Value>> {
    let items = tokio::task::spawn_blocking(|| {
        emotion_refs::list_emotion_references()
            .into_iter()
            .map(|r| {
                json!({
                    "emotion": r.emotion,
                    "speaker": r.speaker,
                    "seconds": r.seconds,
                    "direction": r.direction,
                })
            })
            .collect::<Vec<Value>>()
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))?;
    Ok(Json(Value::Array(items)))
}

// ------------------------------------------------------------------ Script Analysis & Planning

async fn analyze_route(ApiJson(req): ApiJson<AnalyzeRequest>) -> Json<AnalyzeResponse> {
    let a = analyze_script(&req.text);
    let (cps, basis) = duration::get_cps(req.voice.as_deref(), &a.language_hint);
    let est = duration::estimate(&a, Some(cps), 1.0, 1.0, basis);
    let sentences: Vec<SentenceInfo> = a
        .sentences
        .iter()
        .map(|s| {
            let toks = &a.tokens[s.token_start..s.token_end];
            let chars = spoken_char_count(toks);
            SentenceInfo {
                idx: s.idx,
                text: s.text.clone(),
                words: toks.len(),
                seconds: chars as f64 / cps,
                paragraph_idx: s.paragraph_idx,
            }
        })
        .collect();
    Json(AnalyzeResponse {
        word_count: a.word_count,
        char_count: a.char_count,
        sentence_count: a.sentences.len(),
        paragraph_count: a.paragraph_count,
        language_hint: a.language_hint,
        warnings: a.warnings,
        sentences,
        estimate: est,
        cps,
        director_tags: a.director_tags,
    })
}

async fn plan_route(ApiJson(req): ApiJson<PlanRequest>) -> ApiResult<Json<PlanResponse>> {
    let a = analyze_script(&req.text);
    if a.word_count == 0 {
        return Err(ApiError::from(NarraReelError::Script(
            "Your script is empty. Paste or type some text first.".into(),
        )));
    }
    let target = match req.target_seconds {
        Some(t) => {
            if !t.is_finite() || t <= 0.0 {
                return Err(ApiError::unprocessable(
                    "ValidationError",
                    "target_seconds must be greater than zero.",
                ));
            }
            Some(t)
        }
        None => match req.target.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(t_str) => Some(duration::parse_duration(t_str)?),
            None => None,
        },
    };
    let (cps, basis) = duration::get_cps(req.voice.as_deref(), &a.language_hint);
    let p = duration::plan(&a, Some(cps), target, basis);
    Ok(Json(PlanResponse { plan: p, cps }))
}

async fn parse_duration_route(
    ApiJson(req): ApiJson<ParseDurationRequest>,
) -> ApiResult<Json<ParseDurationResponse>> {
    let seconds = duration::parse_duration(&req.text)?;
    Ok(Json(ParseDurationResponse {
        seconds,
        formatted: duration::format_duration(seconds),
    }))
}

// ------------------------------------------------------------------ Previews

async fn preview_voice_route(
    State(state): State<AppState>,
    ApiJson(mut req): ApiJson<VoicePreviewRequest>,
) -> ApiResult<Response> {
    state.check_voice_engine(&req.voice.engine)?;
    req.voice.validate()?;
    emotion_refs::validate_http_emotion_ref(req.voice.emotion_ref.as_deref())?;
    let backend = Arc::clone(&state.backend);
    let bytes = tokio::task::spawn_blocking(move || -> narrareel_core::error::Result<Vec<u8>> {
        let samples = pipeline::preview_audio(&req.text, &req.voice, 2, &backend)?;
        let mut h = Sha256::new();
        for &s in &samples {
            h.update(s.to_le_bytes());
        }
        let key = format!("{:x}", h.finalize())[..12].to_string();
        let folder = config::cache_dir().join("voice_previews");
        fs::create_dir_all(&folder)?;
        let mp3 = folder.join(format!("{key}.mp3"));
        if mp3.is_file() {
            return Ok(fs::read(&mp3)?);
        }
        let nonce = Uuid::new_v4().simple().to_string();
        let tmp_wav = folder.join(format!(".tmp-{nonce}.wav"));
        let tmp_mp3 = folder.join(format!(".tmp-{nonce}.mp3"));
        let _wav_guard = TempFileGuard::new(tmp_wav.clone());
        let mut mp3_guard = TempFileGuard::new(tmp_mp3.clone());
        audio::write_wav(&tmp_wav, &samples, audio::SAMPLE_RATE)?;
        audio::encode_mp3(&tmp_wav, &tmp_mp3, "128k")?;
        let data = fs::read(&tmp_mp3)?;
        if !mp3.is_file() && fs::rename(&tmp_mp3, &mp3).is_ok() {
            mp3_guard.disarm();
        }
        Ok(data)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(([(header::CONTENT_TYPE, "audio/mpeg")], bytes).into_response())
}

async fn preview_frame_route(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<FramePreviewRequest>,
) -> ApiResult<Response> {
    if let Some(t) = req.at {
        if !t.is_finite() || t < 0.0 {
            return Err(ApiError::unprocessable(
                "ValidationError",
                "at must be greater than or equal to 0.",
            ));
        }
    }
    emotion_refs::validate_http_emotion_ref(req.project.voice.emotion_ref.as_deref())?;
    state.check_background(&req.project)?;
    let png = tokio::task::spawn_blocking(move || {
        pipeline::preview_frame(&req.project, req.at, req.word_index)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

// ------------------------------------------------------------------ Fonts, Styles, Formats & Uploads

async fn list_fonts_route(
    ApiQuery(q): ApiQuery<FontsQuery>,
) -> ApiResult<Json<Vec<captions::FontInfo>>> {
    let tag = q.tag;
    let fonts = tokio::task::spawn_blocking(move || captions::list_fonts(tag.as_deref()))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(fonts))
}

async fn font_preview_route(
    State(state): State<AppState>,
    AxumPath(font_id): AxumPath<String>,
    ApiQuery(q): ApiQuery<FontPreviewQuery>,
) -> ApiResult<Response> {
    if q.text.chars().count() > 80 {
        return Err(ApiError::unprocessable(
            "ValidationError",
            "Preview text must be at most 80 characters.",
        ));
    }
    let backend = Arc::clone(&state.backend);
    let (_, png) = tokio::task::spawn_blocking(move || {
        backend.call_op(
            json!({"op": "font_preview", "font_id": font_id, "text": q.text}),
            None,
        )
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("image/png")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("max-age=86400"),
            ),
        ],
        png,
    )
        .into_response())
}

async fn upload_font_route(mut multipart: Multipart) -> ApiResult<Json<captions::FontInfo>> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let orig_name = field.file_name().unwrap_or("font.ttf").to_string();
        let data = read_multipart_limited(
            &mut field,
            MAX_FONT_BYTES,
            "That font file is larger than 10 MB.",
        )
        .await?;
        let info = tokio::task::spawn_blocking(move || captions::add_user_font(&data, &orig_name))
            .await
            .map_err(|e| {
                ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string())
            })??;
        return Ok(Json(info));
    }
    Err(ApiError::unprocessable("ValidationError", "Missing font file."))
}

async fn list_styles_route() -> ApiResult<Json<Vec<captions::CaptionStyle>>> {
    let styles = tokio::task::spawn_blocking(captions::list_styles)
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(styles))
}

async fn save_style_route(
    ApiJson(req): ApiJson<StylePresetRequest>,
) -> ApiResult<Json<captions::CaptionStyle>> {
    let trimmed = req.name.trim().to_string();
    if trimmed.is_empty() || trimmed.chars().count() > 60 {
        return Err(ApiError::unprocessable(
            "StyleError",
            "Style name must be 1 to 60 characters.",
        ));
    }
    let saved = tokio::task::spawn_blocking(move || -> narrareel_core::error::Result<captions::CaptionStyle> {
        let mut style =
            captions::resolve_style(&req.preset, Some(&req.overrides), req.font.as_deref())?;
        style.name = trimmed;
        let path = captions::save_user_style(&style)?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom-style");
        captions::get_style(stem)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(saved))
}

async fn list_formats_route() -> ApiResult<Json<Vec<captions::VideoFormat>>> {
    let formats = tokio::task::spawn_blocking(captions::list_formats)
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(formats))
}

async fn upload_background_route(mut multipart: Multipart) -> ApiResult<Json<Value>> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let orig = field.file_name().unwrap_or("background").to_string();
        let clean_raw: String = orig
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let ext = Path::new(&clean_raw)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!(".{}", s.to_ascii_lowercase()))
            .unwrap_or_default();
        let kind = if matches!(ext.as_str(), ".png" | ".jpg" | ".jpeg" | ".webp" | ".bmp") {
            "image"
        } else if matches!(ext.as_str(), ".mp4" | ".mov" | ".webm" | ".mkv" | ".m4v") {
            "video"
        } else {
            return Err(ApiError::from(NarraReelError::Script(
                "Backgrounds must be an image (png, jpg, webp) or a video (mp4, mov, webm).".into(),
            )));
        };
        let stem_raw = Path::new(&clean_raw)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("background");
        let safe_stem: String = stem_raw.chars().take(100).collect();
        let clean = format!("{safe_stem}{ext}");

        let uploads = config::uploads_dir();
        let nonce = Uuid::new_v4().simple().to_string();
        let tmp = uploads.join(format!(".upload-{nonce}{ext}"));
        let mut guard = TempFileGuard::new(tmp.clone());

        let mut out = tokio::fs::File::create(&tmp)
            .await
            .map_err(NarraReelError::from)?;
        let mut size = 0usize;
        let mut hashed = 0usize;
        let mut head_magic = Vec::with_capacity(16);
        let mut hasher = Sha256::new();

        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|e| ApiError::unprocessable("ValidationError", e.to_string()))?
        {
            size += chunk.len();
            if size > MAX_BACKGROUND_BYTES {
                drop(out);
                return Err(ApiError::from(NarraReelError::Script(
                    "That file is larger than 2 GB.".into(),
                )));
            }
            if head_magic.len() < 16 {
                let need = (16 - head_magic.len()).min(chunk.len());
                head_magic.extend_from_slice(&chunk[..need]);
            }
            if hashed < 1_000_000 {
                let take = (1_000_000 - hashed).min(chunk.len());
                hasher.update(&chunk[..take]);
                hashed += take;
            }
            out.write_all(&chunk).await.map_err(NarraReelError::from)?;
        }
        out.flush().await.map_err(NarraReelError::from)?;
        drop(out);

        if kind == "image" && !has_valid_image_magic(&head_magic, &ext) {
            return Err(ApiError::from(NarraReelError::Script(format!(
                "'{orig}' is not a valid image file."
            ))));
        }

        let tmp_check = tmp.clone();
        let kind_owned = kind.to_string();
        let valid = tokio::task::spawn_blocking(move || {
            if kind_owned == "video" {
                audio::probe_duration(&tmp_check).map(|_| ())
            } else {
                let p_s = tmp_check.to_string_lossy().to_string();
                audio::run_ffmpeg_with_timeout(
                    &[
                        "-v",
                        "error",
                        "-protocol_whitelist",
                        "file",
                        "-i",
                        &p_s,
                        "-frames:v",
                        "1",
                        "-f",
                        "null",
                        "-",
                    ],
                    None,
                    None,
                    Some(Duration::from_secs(15)),
                )
                .map(|_| ())
            }
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))?;

        if let Err(err) = valid {
            return Err(ApiError::from(NarraReelError::Script(format!(
                "'{orig}' could not be read as {kind} ({err})."
            ))));
        }

        hasher.update(size.to_string().as_bytes());
        let digest = format!("{:x}", hasher.finalize())[..8].to_string();
        let final_path = uploads.join(format!("{digest}_{clean}"));
        if final_path.is_file() {
            // Identical content already stored; guard cleans up tmp automatically.
        } else {
            tokio::fs::rename(&tmp, &final_path)
                .await
                .map_err(NarraReelError::from)?;
            guard.disarm();
        }
        return Ok(Json(json!({
            "path": final_path.to_string_lossy(),
            "type": kind,
            "name": clean,
            "size": size,
        })));
    }
    Err(ApiError::unprocessable("ValidationError", "Missing background file."))
}

// ------------------------------------------------------------------ Project & Jobs

fn validate_project_settings(project: &mut ProjectConfig) -> ApiResult<()> {
    project.normalize_and_validate()?;
    emotion_refs::validate_http_emotion_ref(project.voice.emotion_ref.as_deref())?;
    captions::get_format(&project.format)?;
    captions::resolve_style(
        &project.captions.preset,
        Some(&project.captions.overrides),
        project.captions.font.as_deref(),
    )?;
    Ok(())
}

async fn validate_project_route(
    ApiJson(req): ApiJson<ValidateProjectRequest>,
) -> ApiResult<Json<ProjectConfig>> {
    let mut proj: ProjectConfig = serde_json::from_value(req.project).map_err(|e| {
        ApiError::from(NarraReelError::Script(format!(
            "This is not a valid NarraReel project: {e}"
        )))
    })?;
    validate_project_settings(&mut proj)?;
    Ok(Json(proj))
}

async fn create_job_route(
    State(state): State<AppState>,
    ApiJson(mut req): ApiJson<JobRequest>,
) -> ApiResult<Json<Value>> {
    state.check_voice_engine(&req.project.voice.engine)?;
    validate_project_settings(&mut req.project)?;
    state.check_demo_length(&req.project.script)?;
    state.check_background(&req.project)?;
    let runner = Arc::clone(&state.runner);
    let proj = req.project;
    let id = tokio::task::spawn_blocking(move || runner.submit_video(proj, None))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(json!({"job_id": id})))
}

async fn rerender_job_route(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<String>,
    ApiJson(mut req): ApiJson<JobRequest>,
) -> ApiResult<Json<Value>> {
    state.check_voice_engine(&req.project.voice.engine)?;
    validate_project_settings(&mut req.project)?;
    state.check_demo_length(&req.project.script)?;
    state.check_background(&req.project)?;
    let runner = Arc::clone(&state.runner);
    let proj = req.project;
    let id = tokio::task::spawn_blocking(move || runner.submit_video(proj, Some(&job_id)))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(json!({"job_id": id})))
}

async fn recent_jobs_route(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<RecentJobsQuery>,
) -> ApiResult<Json<Vec<Value>>> {
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let runner = Arc::clone(&state.runner);
    let items = tokio::task::spawn_blocking(move || runner.recent(limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))?;
    Ok(Json(items))
}

async fn job_status_route(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    let runner = Arc::clone(&state.runner);
    let val = tokio::task::spawn_blocking(move || -> ApiResult<Value> {
        if let Some(handle) = runner.get(&job_id) {
            if let Ok(rec) = handle.lock() {
                return Ok(rec.public());
            }
        }
        if let Some(folder) = runner.workspace_for(&job_id) {
            let meta = folder.join("job.json");
            if let Ok(raw) = fs::read_to_string(&meta) {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    return Ok(val);
                }
            }
        }
        Err(ApiError::not_found("That job doesn't exist."))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;
    Ok(Json(val))
}

async fn job_events_route(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<String>,
) -> ApiResult<Response> {
    let handle = state.runner.get(&job_id).ok_or_else(|| {
        ApiError::not_found("That job doesn't exist (the app may have been restarted).")
    })?;
    let notify = handle
        .lock()
        .map(|r| Arc::clone(&r.notify))
        .map_err(|_| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", "Job lock error."))?;

    let (tx, rx) = tokio::sync::mpsc::channel::<std::result::Result<Event, Infallible>>(64);

    tokio::spawn(async move {
        let mut sent = 0usize;
        loop {
            // Register Notify waiter BEFORE locking & reading state so zero wakeups are ever lost!
            let notified = notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            let (fresh, finished, end_payload) = {
                let Ok(rec) = handle.lock() else {
                    break;
                };
                let evs = rec.events[sent..].to_vec();
                let fin = rec.finished();
                let end_val = if fin { Some(rec.public()) } else { None };
                (evs, fin, end_val)
            };

            for ev in fresh {
                sent += 1;
                if let Ok(data) = serde_json::to_string(&ev) {
                    if tx
                        .send(Ok(Event::default().event("progress").data(data)))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }

            if finished {
                let more = handle
                    .lock()
                    .map(|r| r.events.len() > sent)
                    .unwrap_or(false);
                if more {
                    continue;
                }
                if let Some(payload) = end_payload {
                    if let Ok(data) = serde_json::to_string(&payload) {
                        let _ = tx.send(Ok(Event::default().event("end").data(data))).await;
                    }
                }
                return;
            }

            notified.await;
        }
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx);
    let mut resp = Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response();
    resp.headers_mut().insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    Ok(resp)
}

async fn cancel_job_route(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    let Some(cancelled) = state.runner.cancel(&job_id) else {
        return Err(ApiError::not_found(
            "That job doesn't exist (the app may have been restarted).",
        ));
    };
    Ok(Json(json!({"cancelled": cancelled})))
}

async fn job_file_route(
    State(state): State<AppState>,
    AxumPath((job_id, name)): AxumPath<(String, String)>,
    ApiQuery(q): ApiQuery<FileDownloadQuery>,
    req: Request,
) -> ApiResult<Response> {
    if !DOWNLOADABLE.contains(&name.as_str()) {
        return Err(ApiError::not_found("No such file."));
    }
    let download = q.is_download();
    let runner = Arc::clone(&state.runner);
    let name_for_lookup = name.clone();
    let (path, disposition) = tokio::task::spawn_blocking(move || -> ApiResult<(PathBuf, Option<HeaderValue>)> {
        let folder = runner
            .workspace_for(&job_id)
            .ok_or_else(|| ApiError::not_found("That file isn't available (yet)."))?;
        let path = folder.join(&name_for_lookup);
        if !path.is_file() {
            return Err(ApiError::not_found("That file isn't available (yet)."));
        }
        let disp = if download {
            let mut filename = name_for_lookup.clone();
            if let Ok(raw) = fs::read_to_string(folder.join("project.narrareel.json")) {
                if let Ok(proj) = serde_json::from_str::<Value>(&raw) {
                    let script = proj.get("script").and_then(|v| v.as_str()).unwrap_or("");
                    let fmt = proj.get("format").and_then(|v| v.as_str()).unwrap_or("reels");
                    let stem_x = pipeline::export_name(script, fmt, "x");
                    let stem = stem_x.strip_suffix(".x").unwrap_or(&stem_x);
                    let ext = Path::new(&name_for_lookup)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    filename = if name_for_lookup.starts_with("output") && !ext.is_empty() {
                        format!("{stem}.{ext}")
                    } else {
                        format!("{stem}_{name_for_lookup}")
                    };
                }
            }
            Some(content_disposition_attachment(&filename))
        } else {
            None
        };
        Ok((path, disp))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "ServerError", e.to_string()))??;

    let mime = match Path::new(&name).extension().and_then(|s| s.to_str()) {
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("srt") => "application/x-subrip; charset=utf-8",
        Some("vtt") => "text/vtt; charset=utf-8",
        Some("ass") => "text/plain; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    };
    serve_file_with_range(&path, mime, req, disposition).await
}

// ------------------------------------------------------------------ SPA static fallback

async fn spa_fallback(State(state): State<AppState>, req: Request) -> Response {
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") || path == "/api" {
        return ApiError::not_found("Unknown API route.").into_response();
    }
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return ApiError::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "HTTPError",
            "Method Not Allowed",
        )
        .into_response();
    }
    let index = state.static_dir.join("index.html");
    if !index.is_file() {
        return Json(json!({
            "message": "NarraReel API is running, but the web app is not built.",
            "hint": "Run `npm ci` and `npm run build:wheel` in frontend/, then restart NarraReel.",
        }))
        .into_response();
    }
    let rel = path.trim_start_matches('/');
    if !rel.is_empty() && !rel.contains("..") {
        let cand = state.static_dir.join(rel);
        if cand.is_file() && config::is_subpath(&cand, &state.static_dir) {
            let mime = guess_static_mime(&cand);
            return serve_file_with_range(&cand, mime, req, None)
                .await
                .unwrap_or_else(|e| e.into_response());
        }
    }
    serve_file_with_range(&index, "text/html; charset=utf-8", req, None)
        .await
        .unwrap_or_else(|e| e.into_response())
}

fn guess_static_mime(p: &Path) -> &'static str {
    match p.extension().and_then(|s| s.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

// ------------------------------------------------------------------ Router & Server Entrypoint

pub fn is_loopback_host(host: &str) -> bool {
    let bare = host.trim().trim_start_matches('[').trim_end_matches(']');
    matches!(bare, "127.0.0.1" | "localhost" | "::1")
}

pub fn build_router(opts: ServerOptions) -> (Router, AppState) {
    let backend = Arc::new(SpeechBackend::new());
    let runner = Arc::new(JobRunner::new(opts.jobs_base.clone(), Arc::clone(&backend)));
    let static_dir = opts.static_dir.unwrap_or_else(config::static_ui_dir);
    let private_engines: HashSet<&'static str> = if opts.demo {
        ["chatterbox", "qwen", "ollama"].into_iter().collect()
    } else {
        HashSet::new()
    };
    let clean_token = opts
        .token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());

    let state = AppState {
        backend,
        runner,
        demo: opts.demo,
        token_digest: clean_token.map(|t| Sha256::digest(t.as_bytes()).into()),
        static_dir: static_dir.clone(),
        private_engines,
    };

    let mut router = Router::new()
        // System & storage
        .route("/api/health", get(health))
        .route("/api/engines", get(list_engines))
        .route("/api/engines/{engine_id}/prepare", post(prepare_engine_route))
        .route("/api/engines/{engine_id}/install", post(install_engine_route))
        .route("/api/storage/models", get(storage_info_route).put(storage_set_route))
        .route("/api/storage/folders", get(storage_folders_route))
        .route("/api/storage/models/keep", post(storage_keep_route))
        // Voices & cloning
        .route("/api/voices", get(list_voices))
        .route("/api/voices/{engine}/{voice_id}/sample", get(voice_sample))
        .route("/api/voices/guided-text", get(guided_text))
        .route(
            "/api/voices/clone/check",
            post(clone_check_route).layer(DefaultBodyLimit::max(MAX_CLONE_UPLOAD_BYTES + 1024 * 1024)),
        )
        .route(
            "/api/voices/clone",
            post(clone_voice_route).layer(DefaultBodyLimit::max(MAX_CLONE_UPLOAD_BYTES + 1024 * 1024)),
        )
        .route("/api/voices/custom", get(custom_voices))
        .route(
            "/api/voices/custom/import",
            post(import_custom_voice_route)
                .layer(DefaultBodyLimit::max(MAX_IMPORT_ZIP_BYTES + 1024 * 1024)),
        )
        .route("/api/voices/custom/{voice_id}", delete(delete_custom_voice))
        .route("/api/voices/custom/{voice_id}/models", get(personal_models_route))
        .route("/api/voices/custom/{voice_id}/transcript", put(save_transcript_route))
        .route("/api/voices/custom/{voice_id}/reference.mp3", get(custom_voice_reference))
        .route("/api/voices/custom/{voice_id}/export", get(export_custom_voice_route))
        .route("/api/voices/emotion-references", get(list_emotion_refs))
        // Script & previews
        .route("/api/analyze", post(analyze_route))
        .route("/api/plan", post(plan_route))
        .route("/api/duration/parse", post(parse_duration_route))
        .route("/api/preview/voice", post(preview_voice_route))
        .route("/api/preview/frame", post(preview_frame_route))
        // Fonts, presets & backgrounds
        .route("/api/fonts", get(list_fonts_route))
        .route(
            "/api/fonts",
            post(upload_font_route).layer(DefaultBodyLimit::max(MAX_FONT_BYTES + 1024 * 1024)),
        )
        .route("/api/fonts/{font_id}/preview.png", get(font_preview_route))
        .route("/api/presets/styles", get(list_styles_route).post(save_style_route))
        .route("/api/presets/formats", get(list_formats_route))
        .route(
            "/api/backgrounds",
            post(upload_background_route)
                .layer(DefaultBodyLimit::max(MAX_BACKGROUND_BYTES + 1024 * 1024)),
        )
        // Project & jobs
        .route("/api/project/validate", post(validate_project_route))
        .route("/api/jobs", get(recent_jobs_route).post(create_job_route))
        .route("/api/jobs/{job_id}", get(job_status_route))
        .route("/api/jobs/{job_id}/events", get(job_events_route))
        .route("/api/tasks/{task_id}/events", get(job_events_route))
        .route("/api/jobs/{job_id}/cancel", post(cancel_job_route))
        .route("/api/jobs/{job_id}/rerender", post(rerender_job_route))
        .route("/api/jobs/{job_id}/files/{name}", get(job_file_route));

    let assets_dir = static_dir.join("assets");
    if assets_dir.is_dir() {
        router = router.nest_service("/assets", ServeDir::new(assets_dir));
    }
    router = router
        .fallback(spa_fallback)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_and_demo_middleware,
        ));

    if opts.dev {
        let cors = CorsLayer::new()
            .allow_origin([
                HeaderValue::from_static("http://localhost:5173"),
                HeaderValue::from_static("http://127.0.0.1:5173"),
            ])
            .allow_methods(AllowMethods::mirror_request())
            .allow_headers(AllowHeaders::mirror_request());
        router = router.layer(cors);
    }

    (router.with_state(state.clone()), state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

pub async fn serve(host: &str, port: u16, opts: ServerOptions) -> std::io::Result<()> {
    serve_with_ready(host, port, opts, None::<fn(std::net::SocketAddr)>).await
}

pub async fn serve_with_ready<F>(
    host: &str,
    port: u16,
    opts: ServerOptions,
    on_ready: Option<F>,
) -> std::io::Result<()>
where
    F: FnOnce(std::net::SocketAddr) + Send + 'static,
{
    let has_token = opts
        .token
        .as_deref()
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false);
    if !is_loopback_host(host) && !has_token {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "Binding to {host} exposes NarraReel to your network. Set NARRAREEL_TOKEN first, or bind to 127.0.0.1."
            ),
        ));
    }
    let bare = host.trim().trim_start_matches('[').trim_end_matches(']');
    let addr = if bare.contains(':') {
        format!("[{bare}]:{port}")
    } else {
        format!("{bare}:{port}")
    };
    let (app, state) = build_router(opts);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    let bound = listener.local_addr()?;
    let display_host = if bare.contains(':') {
        format!("[{bare}]")
    } else {
        bare.to_string()
    };
    println!(
        "NarraReel is running at http://{display_host}:{}  (Ctrl+C to stop)",
        bound.port()
    );
    if let Some(cb) = on_ready {
        cb(bound);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            let runner = Arc::clone(&state.runner);
            let backend = Arc::clone(&state.backend);
            let _ = tokio::task::spawn_blocking(move || {
                runner.shutdown();
                backend.shutdown();
            })
            .await;
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn read_json(resp: Response) -> (StatusCode, Value) {
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, val)
    }

    #[tokio::test]
    async fn invalid_project_settings_fail_before_rendering() {
        let (app, state) = build_router(ServerOptions::default());
        for project in [
            json!({"script": "Hello", "format": "unknown"}),
            json!({"script": "Hello", "voice": {
                "engine": "kokoro", "voice_id": "af_heart", "emotion_ref": "invalid.wav"
            }}),
        ] {
            for path in ["/api/project/validate", "/api/preview/frame", "/api/jobs", "/api/jobs/old/rerender"] {
                let request = Request::post(path)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"project": project}).to_string()))
                    .unwrap();
                let response = app.clone().oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY, "{path}");
            }
        }
        state.runner.shutdown();
    }

    #[tokio::test]
    async fn test_health_analyze_plan_presets_auth_and_cors() {
        let (app, state) = build_router(ServerOptions {
            dev: true,
            token: Some("secret123".into()),
            ..Default::default()
        });

        // /api/health accessible without token
        let resp = app
            .clone()
            .oneshot(Request::builder().uri("/api/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (st, body) = read_json(resp).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["auth_required"], json!(true));

        // Dev CORS mirrors Authorization header (not wildcard *)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("OPTIONS")
                    .uri("/api/analyze")
                    .header("origin", "http://localhost:5173")
                    .header("access-control-request-method", "POST")
                    .header("access-control-request-headers", "authorization, content-type")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let allow_h = resp
            .headers()
            .get("access-control-allow-headers")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(allow_h.to_ascii_lowercase().contains("authorization"));

        // /api/analyze blocked without token
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/analyze")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"Hello world."}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // Empty Bearer falls back to ?token=
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/analyze?token=secret123")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer ")
                    .body(Body::from(r#"{"text":"[relief] Hello *world*."}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (st, body) = read_json(resp).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["word_count"], json!(2));
        assert_eq!(body["director_tags"], json!(1));

        // Guided text keys match frontend (energetic, calm, hindi, consent)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/voices/guided-text?token=secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let (st, body) = read_json(resp).await;
        assert_eq!(st, StatusCode::OK);
        assert!(body.get("energetic").and_then(|v| v.as_str()).is_some());
        assert!(body.get("calm").and_then(|v| v.as_str()).is_some());
        assert!(body.get("hindi").and_then(|v| v.as_str()).is_some());
        assert!(body["consent"].as_str().unwrap().contains("impersonate"));

        // Malformed JSON returns structured JSON ValidationError (not plain text!)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/analyze?token=secret123")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"wrong": 1}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (st, body) = read_json(resp).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["type"], json!("ValidationError"));

        // Unknown emotion_ref path rejected over HTTP
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/preview/voice?token=secret123")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"text":"Hi.","voice":{"engine":"chatterbox","voice_id":"test","emotion_ref":"C:\\Windows\\win.ini"}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

        // Non-GET to non-API returns 405
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/nonexistent-page")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);

        state.runner.shutdown();
    }

    #[tokio::test]
    async fn test_range_streaming_unicode_disposition_and_security_guards() {
        let tmp = tempfile::tempdir().unwrap();
        let job_dir = tmp.path().join("2026-12-27_120000_abcdef");
        fs::create_dir_all(&job_dir).unwrap();
        fs::write(job_dir.join("voice.mp3"), b"0123456789abcdefghij").unwrap();
        fs::write(
            job_dir.join("project.narrareel.json"),
            r#"{"script":"नमस्ते दुनिया आज","format":"reels"}"#,
        )
        .unwrap();

        let (app, state) = build_router(ServerOptions {
            jobs_base: Some(tmp.path().to_path_buf()),
            token: Some("   ".into()), // blank token normalizes to None!
            ..Default::default()
        });
        assert!(state.token_digest.is_none());

        // Range request returns 206 Partial Content
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/jobs/2026-12-27_120000_abcdef/files/voice.mp3?download=1")
                    .header("range", "bytes=0-4")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        let disp = resp
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(disp.contains("attachment;"));
        assert!(disp.contains("filename*=UTF-8''"));
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&bytes[..], b"01234");

        // workspace_for(".") must be rejected!
        assert!(state.runner.workspace_for(".").is_none());
        assert!(state.runner.workspace_for("..").is_none());

        // Non-loopback bind without token must fail!
        for demo in [false, true] {
            let opts = ServerOptions { demo, token: Some("  ".into()), ..Default::default() };
            let err = serve("0.0.0.0", 0, opts).await.unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        }

        state.runner.shutdown();
    }

    #[tokio::test]
    async fn test_demo_and_auth_ordering_and_task_sse() {
        let (app, state) = build_router(ServerOptions {
            demo: true,
            token: Some("tok".into()),
            ..Default::default()
        });
        // Auth checked BEFORE demo -> 401 Unauthorized (not 403 DemoLimit)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/voices/custom")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // With token in demo mode -> 403 DemoLimit
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/voices/custom?token=tok")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // Task execution with catch_unwind survival
        let panic_id = state
            .runner
            .submit_task("test", Box::new(|_, _, _| panic!("boom")))
            .unwrap();
        let ok_id = state
            .runner
            .submit_task("test", Box::new(|_, _, _| Ok(json!({"ok": true}))))
            .unwrap();
        tokio::time::sleep(Duration::from_millis(120)).await;
        let panic_pub = state.runner.get(&panic_id).unwrap().lock().unwrap().public();
        let ok_pub = state.runner.get(&ok_id).unwrap().lock().unwrap().public();
        assert_eq!(panic_pub["status"], json!("failed"));
        assert!(panic_pub["error"].as_str().unwrap().contains("boom"));
        assert_eq!(ok_pub["status"], json!("done"));

        state.runner.shutdown();
    }
}
