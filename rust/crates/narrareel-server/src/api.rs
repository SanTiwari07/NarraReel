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
        ;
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
