use crate::analyze::{analyze_script, is_combining_mark, synthesis_units, SynthUnit};
use crate::audio::{self, SAMPLE_RATE};
use crate::captions::{self, build_captions, build_srt, build_vtt};
use crate::config;
use crate::director;
use crate::duration;
use crate::error::{NarraReelError, Result};
use crate::models::{
    ProgressEvent, ProjectConfig, ScriptAnalysis, SynthesisResult, VoiceSelection, WordTiming,
};
use crate::render::{render, render_frame, RenderSpec};
use crate::timing::{
    enforce_quality, estimate_script_timings, estimate_timings, native_timings, MIN_WORD_SECONDS,
};
use crate::worker::{SpeechBackend, VoiceMeta};
use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const MAX_TEMPO_CORRECTION: f64 = 0.06;
pub const TARGET_TOLERANCE: f64 = 0.02;

// ------------------------------------------------------------------ Workspace

#[derive(Debug, Clone)]
pub struct Workspace {
    pub path: PathBuf,
}

impl Workspace {
    pub fn new(path: PathBuf) -> Result<Self> {
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn create(base: Option<PathBuf>) -> Result<Self> {
        let root = base.unwrap_or_else(config::jobs_dir);
        fs::create_dir_all(&root)?;
        for _ in 0..20 {
            let stamp = Local::now().format("%Y-%m-%d_%H%M%S");
            let hex = &Uuid::new_v4().simple().to_string()[..6];
            let p = root.join(format!("{stamp}_{hex}"));
            if fs::create_dir(&p).is_ok() {
                return Ok(Self { path: p });
            }
        }
        Err(NarraReelError::Script(
            "Could not create a unique job folder.".into(),
        ))
    }

    pub fn id(&self) -> String {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub fn write_json<T: Serialize>(&self, name: &str, data: &T) -> Result<PathBuf> {
        let p = self.file(name);
        fs::write(&p, serde_json::to_string_pretty(data)?)?;
        Ok(p)
    }

    pub fn read_json<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Result<T> {
        let raw = fs::read_to_string(self.file(name))?;
        Ok(serde_json::from_str(&raw)?)
    }
}

pub fn list_jobs(base: Option<&Path>) -> Vec<PathBuf> {
    let owned;
    let dir = match base {
        Some(p) => p,
        None => {
            owned = config::data_dir().join("jobs");
            &owned
        }
    };
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut jobs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    jobs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    jobs
}

pub fn clean_jobs(
    keep: Option<usize>,
    max_age_days: f64,
    base: Option<&Path>,
    dry_run: bool,
) -> Vec<PathBuf> {
    let keep_n = keep.unwrap_or_else(|| config::load_settings().keep_jobs);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let owned_dir;
    let jobs_base = match base {
        Some(p) => p,
        None => {
            owned_dir = if dry_run {
                config::data_dir().join("jobs")
            } else {
                config::jobs_dir()
            };
            &owned_dir
        }
    };
    let mut removed = Vec::new();
    for (idx, job) in list_jobs(Some(jobs_base)).into_iter().enumerate() {
        if idx < keep_n {
            continue;
        }
        let mtime = fs::metadata(&job)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(now);
        let age_days = (now - mtime) / 86400.0;
        if age_days >= max_age_days {
            if !dry_run {
                let _ = fs::remove_dir_all(&job);
            }
            removed.push(job);
        }
    }
    removed
}

// ------------------------------------------------------------------ SentenceCache

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheMeta {
    trim_offset: f64,
    words: Option<Vec<(String, f64, f64)>>,
    native_speed: bool,
    engine_version: String,
    voice_key: String,
}

#[derive(Debug, Clone)]
pub struct CachedClip {
    pub samples: Vec<f32>,
    pub words: Option<Vec<(String, f64, f64)>>,
    pub trim_offset: f64,
    pub native_speed: bool,
}

pub struct SentenceCache {
    pub dir: PathBuf,
}

impl SentenceCache {
    pub fn new(dir: Option<PathBuf>, create: bool) -> Self {
        let p = dir.unwrap_or_else(|| config::data_dir().join("cache").join("sentences_rs"));
        if create {
            let _ = fs::create_dir_all(&p);
        }
        Self { dir: p }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn make_key(
        engine: &str,
        engine_version: &str,
        voice_key: &str,
        engine_speed: f64,
        key_energy: Option<f64>,
        text: &str,
        mood: Option<&str>,
        style: &str,
        expressive: bool,
        emotion_ref: Option<&str>,
        emotion_strength: f64,
    ) -> String {
        let payload = serde_json::json!({
            "v": 3,
            "engine": engine,
            "engine_version": engine_version,
            "voice_key": voice_key,
            "speed": (engine_speed * 1000.0).round() / 1000.0,
            "energy": key_energy.map(|e| (e * 1000.0).round() / 1000.0),
            "text": text,
            "mood": mood,
            "style": style,
            "expressive": expressive,
            "emotion_ref": emotion_ref,
            "emotion_strength": (emotion_strength * 1000.0).round() / 1000.0,
        });
        let mut h = Sha256::new();
        h.update(payload.to_string().as_bytes());
        format!("{:x}", h.finalize())
    }

    pub fn get(&self, key: &str, expected_version: &str, expected_voice_key: &str) -> Option<CachedClip> {
        let wav = self.dir.join(format!("{key}.wav"));
        let meta_p = self.dir.join(format!("{key}.json"));
        if !wav.is_file() || !meta_p.is_file() {
            return None;
        }
        let meta: CacheMeta = serde_json::from_str(&fs::read_to_string(&meta_p).ok()?).ok()?;
        if meta.engine_version != expected_version || meta.voice_key != expected_voice_key {
            return None;
        }
        let (samples, sr) = audio::read_wav(&wav).ok()?;
        if sr != SAMPLE_RATE || samples.is_empty() {
            return None;
        }
        // Refresh mtime for LRU retention (best-effort).
        if let Ok(f) = fs::OpenOptions::new().write(true).open(&wav) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(CachedClip {
            samples,
            words: meta.words,
            trim_offset: meta.trim_offset,
            native_speed: meta.native_speed,
        })
    }

    pub fn put(
        &self,
        key: &str,
        clip: &CachedClip,
        engine_version: &str,
        voice_key: &str,
    ) {
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let nonce = Uuid::new_v4().simple().to_string();
        let tmp_wav = self.dir.join(format!(".tmp-{key}-{nonce}.wav"));
        let tmp_meta = self.dir.join(format!(".tmp-{key}-{nonce}.json"));
        let wav = self.dir.join(format!("{key}.wav"));
        let meta_p = self.dir.join(format!("{key}.json"));

        let meta = CacheMeta {
            trim_offset: clip.trim_offset,
            words: clip.words.clone(),
            native_speed: clip.native_speed,
            engine_version: engine_version.to_string(),
            voice_key: voice_key.to_string(),
        };
        let Ok(json) = serde_json::to_string(&meta) else {
            return;
        };

        // Atomic publish: write temp files completely, rename .wav first, then .json.
        if audio::write_wav(&tmp_wav, &clip.samples, SAMPLE_RATE).is_err()
            || fs::write(&tmp_meta, json).is_err()
        {
            let _ = fs::remove_file(&tmp_wav);
            let _ = fs::remove_file(&tmp_meta);
            return;
        }
        if fs::rename(&tmp_wav, &wav).is_err() {
            let _ = fs::remove_file(&tmp_wav);
            let _ = fs::remove_file(&tmp_meta);
            return;
        }
        if fs::rename(&tmp_meta, &meta_p).is_err() {
            let _ = fs::remove_file(&tmp_meta);
        }
    }

    pub fn clean(&self, max_age_days: f64, dry_run: bool) -> usize {
        if !self.dir.is_dir() {
            return 0;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let mut count = 0usize;
        let Ok(rd) = fs::read_dir(&self.dir) else {
            return 0;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let ext = p.extension().and_then(|s| s.to_str());
            if ext == Some("wav") {
                let mtime = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(now);
                if (now - mtime) / 86400.0 >= max_age_days {
                    if !dry_run {
                        let _ = fs::remove_file(&p);
                        let _ = fs::remove_file(p.with_extension("json"));
                    }
                    count += 1;
                }
            } else if ext == Some("json") && !p.with_extension("wav").is_file() {
                // Orphaned metadata sidecar without its WAV
                if !dry_run {
                    let _ = fs::remove_file(&p);
                }
            }
        }
        count
    }
}

// ------------------------------------------------------------------ speak

pub struct SpeakOptions {
    pub target_seconds: Option<f64>,
    pub pause_scale: Option<f64>,
    pub plan_option: String, // "adjust_delivery" | "speed_only"
    pub timing: String,      // "auto" | "estimated" | "aligned"
    pub loudness: Option<f64>,
    pub energy_processing: bool,
    pub use_cache: bool,
}

impl Default for SpeakOptions {
    fn default() -> Self {
        Self {
            target_seconds: None,
            pause_scale: None,
            plan_option: "adjust_delivery".to_string(),
            timing: "auto".to_string(),
            loudness: None,
            energy_processing: true,
            use_cache: true,
        }
    }
}

struct Clip {
    unit: SynthUnit,
    samples: Vec<f32>,
    words: Option<Vec<(String, f64, f64)>>,
    trim_offset: f64,
    tempo: f64,
}

impl Clip {
    fn seconds(&self) -> f64 {
        self.samples.len() as f64 / SAMPLE_RATE as f64
    }
}

fn emit(cb: Option<&(dyn Fn(ProgressEvent) + Sync)>, stage: &str, fraction: f64, message: &str) {
    if let Some(f) = cb {
        f(ProgressEvent {
            stage: stage.to_string(),
            fraction: fraction.clamp(0.0, 1.0),
            message: message.to_string(),
            detail: HashMap::new(),
        });
    }
}

fn check_cancel(cancel: Option<&Arc<AtomicBool>>) -> Result<()> {
    if let Some(flag) = cancel {
        if flag.load(Ordering::Relaxed) {
            return Err(NarraReelError::Cancelled);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn synthesize_units(
    backend: &SpeechBackend,
    voice: &VoiceSelection,
    meta: &VoiceMeta,
    units: &[SynthUnit],
    cache: Option<&SentenceCache>,
    expressive: bool,
    base_fraction: f64,
    span_fraction: f64,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<Vec<Clip>> {
    let engine_speed = if meta.native_speed { voice.speed } else { 1.0 };
    let base_tempo = if meta.native_speed { 1.0 } else { voice.speed };
    let key_energy = if meta.energy_control != "none" {
        Some(voice.energy)
    } else {
        None
    };
    let mut engine_voice = voice.clone();
    engine_voice.speed = engine_speed;

    let mut clips = Vec::with_capacity(units.len());
    for (idx, unit) in units.iter().enumerate() {
        check_cancel(cancel)?;
        let spoken_key_text = if voice.style == "turbo" {
            unit.tts_text.as_deref().unwrap_or(&unit.text)
        } else {
            &unit.text
        };
        let key = SentenceCache::make_key(
            &voice.engine,
            &meta.engine_version,
            &meta.voice_key,
            engine_speed,
            key_energy,
            spoken_key_text,
            if expressive {
                unit.mood.as_deref()
            } else {
                None
            },
            &voice.style,
            expressive,
            voice.emotion_ref.as_deref(),
            voice.emotion_strength,
        );

        let cached = if let Some(c) = cache.and_then(|c| c.get(&key, &meta.engine_version, &meta.voice_key)) {
            c
        } else {
            let raw = backend.synthesize(unit, &engine_voice, idx)?;
            if raw.samples.is_empty() {
                let preview: String = unit.text.chars().take(60).collect();
                return Err(NarraReelError::Engine(format!(
                    "The voice produced no audio for: {preview:?}"
                )));
            }
            let resampled = audio::resample(&raw.samples, raw.sample_rate, SAMPLE_RATE)?;
            let pad_ms = if expressive { 45.0 } else { 30.0 };
            let thresh = if expressive { -48.0 } else { -45.0 };
            let (trimmed, trim_offset) = audio::trim_silence(&resampled, SAMPLE_RATE, thresh, pad_ms);
            let item = CachedClip {
                samples: trimmed,
                words: raw.words,
                trim_offset,
                native_speed: raw.native_speed,
            };
            if let Some(c) = cache {
                c.put(&key, &item, &raw.engine_version, &raw.voice_key);
            }
            item
        };

        let mut unit_tempo = base_tempo;
        if expressive && !cached.native_speed && unit.mood.is_some() {
            unit_tempo = (base_tempo * director::mood_tempo(unit.mood.as_deref())).clamp(0.5, 2.0);
        }
        let mut samples = if (unit_tempo - 1.0).abs() > 1e-4 {
            audio::change_tempo(&cached.samples, unit_tempo, SAMPLE_RATE)?
        } else {
            cached.samples
        };
        if expressive && unit.mood.is_some() {
            samples = audio::apply_mood_eq(&samples, unit.mood.as_deref(), SAMPLE_RATE)?;
            samples = audio::apply_mood_gain(&samples, director::mood_gain_db(unit.mood.as_deref()));
        }

        let done = idx + 1;
        let msg = if expressive {
            format!("Generating voice (beat {done}/{})", units.len())
        } else {
            format!("Generating voice (sentence {done}/{})", units.len())
        };
        emit(
            progress,
            "voice",
            base_fraction + span_fraction * (done as f64 / units.len().max(1) as f64),
            &msg,
        );
        clips.push(Clip {
            unit: unit.clone(),
            samples,
            words: cached.words,
            trim_offset: cached.trim_offset,
            tempo: unit_tempo,
        });
    }
    Ok(clips)
}

fn target_report(
    analysis: &ScriptAnalysis,
    duration_s: f64,
    target: Option<f64>,
) -> (Option<bool>, Option<String>) {
    let Some(t) = target.filter(|&v| v.is_finite() && v > 0.0) else {
        return (None, None);
    };
    if (duration_s - t).abs() <= TARGET_TOLERANCE * t {
        return (Some(true), None);
    }
    let wps = if duration_s > 0.0 {
        analysis.word_count as f64 / duration_s
    } else {
        0.0
    };
    let words = ((duration_s - t).abs() * wps).round() as usize;
    let verb = if duration_s > t { "Cut" } else { "Add" };
    (
        Some(false),
        Some(format!(
            "Your audio is {} (target {}). {verb} about {words} words for an exact fit.",
            duration::format_duration(duration_s),
            duration::format_duration(t)
        )),
    )
}

pub fn speak(
    script: &str,
    voice: &VoiceSelection,
    ws: &Workspace,
    opts: &SpeakOptions,
    backend: &SpeechBackend,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<SynthesisResult> {
    let analysis = analyze_script(script);
    speak_analysis(&analysis, voice, ws, opts, backend, progress, cancel)
}

pub fn speak_analysis(
    analysis: &ScriptAnalysis,
    voice: &VoiceSelection,
    ws: &Workspace,
    opts: &SpeakOptions,
    backend: &SpeechBackend,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<SynthesisResult> {
    emit(progress, "prepare", 0.0, "Analysing script");
    if analysis.word_count == 0 {
        return Err(NarraReelError::Script(
            "Your script is empty. Paste or type some text first.".into(),
        ));
    }
    let mut voice_clean = voice.clone();
    voice_clean.validate()?;
    if let Some(t) = opts.target_seconds {
        if !t.is_finite() || t <= 0.0 {
            return Err(NarraReelError::Script(
                "Target duration must be longer than zero.".into(),
            ));
        }
    }
    if let Some(sc) = opts.pause_scale {
        if !sc.is_finite() || sc <= 0.0 {
            return Err(NarraReelError::Script(
                "Pause scale must be positive.".into(),
            ));
        }
    }
    if let Some(lufs) = opts.loudness {
        if !(-30.0..=-6.0).contains(&lufs) {
            return Err(NarraReelError::Script(
                "Loudness target must be between -30 and -6 LUFS.".into(),
            ));
        }
    }
    let target_opt = opts.target_seconds.filter(|&t| t.is_finite() && t > 0.0);

    let expressive =
        voice_clean.expressive || voice_clean.emotion_ref.is_some() || analysis.director_tags > 0;
    let units = synthesis_units(analysis, 60, expressive, 34);
    let (cps, basis) = duration::get_cps(Some(&voice_clean.voice_ref()), &analysis.language_hint);

    let mut speed = voice_clean.speed;
    let mut scale = opts.pause_scale.unwrap_or(1.0);
    if let Some(target_s) = target_opt {
        let p = duration::plan(analysis, Some(cps), Some(target_s), basis);
        if let Some(opt) = p.options.iter().find(|o| o.kind == opts.plan_option) {
            if let Some(sp) = opt.speed {
                speed = sp;
            }
            if let Some(sc) = opt.pause_scale {
                scale = sc;
            }
        }
    }
    speed = speed.clamp(duration::MIN_SPEED, duration::MAX_SPEED);

    let cache = if opts.use_cache {
        Some(SentenceCache::new(None, true))
    } else {
        None
    };

    emit(progress, "prepare", 0.02, "Preparing voice");
    let meta = backend.voice_meta(&voice_clean)?;
    let lo_total = duration::layout_total(analysis, &units, duration::SCALE_MIN, expressive);
    let hi_total = duration::layout_total(analysis, &units, duration::SCALE_MAX, expressive);

    let tempo_fit = |speech: f64, target_s: f64| -> (f64, bool) {
        let budget = target_s - speech;
        if (lo_total..=hi_total).contains(&budget) {
            return (1.0, true);
        }
        let edge_total = if budget > hi_total { hi_total } else { lo_total };
        let needed = target_s - edge_total;
        let wanted = if needed > 0.0 {
            speech / needed
        } else {
            1.0 + 10.0 * MAX_TEMPO_CORRECTION
        };
        let factor = wanted.clamp(1.0 - MAX_TEMPO_CORRECTION, 1.0 + MAX_TEMPO_CORRECTION);
        (factor, (wanted - factor).abs() < 1e-9)
    };

    let mut used_voice = voice_clean.clone();
    let mut clips = Vec::new();
    let mut speech_actual = 0.0;

    for attempt in 0..2 {
        speed = speed.clamp(duration::MIN_SPEED, duration::MAX_SPEED);
        used_voice.speed = speed;
        clips = synthesize_units(
            backend,
            &used_voice,
            &meta,
            &units,
            cache.as_ref(),
            expressive,
            0.02,
            0.76,
            progress,
            cancel,
        )?;
        speech_actual = clips.iter().map(|c| c.seconds()).sum();
        let Some(target_s) = target_opt else {
            break;
        };
        if attempt == 1 {
            break;
        }
        let planned = duration::speech_seconds(analysis, cps, speed);
        if (speech_actual - planned).abs() <= 0.03 * planned && tempo_fit(speech_actual, target_s).1
        {
            break;
        }
        let measured_cps = analysis.char_count as f64 / (speech_actual * used_voice.speed).max(1e-6);
        let replan = duration::plan(analysis, Some(measured_cps), Some(target_s), "calibrated");
        if let Some(opt) = replan.options.iter().find(|o| o.kind == opts.plan_option) {
            let new_speed = opt
                .speed
                .unwrap_or(speed)
                .clamp(duration::MIN_SPEED, duration::MAX_SPEED);
            if (new_speed - speed).abs() < 0.02 {
                break;
            }
            speed = new_speed;
            scale = opt.pause_scale.unwrap_or(scale);
        } else {
            break;
        }
    }

    if let Some(target_s) = target_opt {
        let (factor, _) = tempo_fit(speech_actual, target_s);
        if (factor - 1.0).abs() > 1e-6 {
            for clip in &mut clips {
                clip.samples = audio::change_tempo(&clip.samples, factor, SAMPLE_RATE)?;
                clip.tempo *= factor;
            }
            speech_actual = clips.iter().map(|c| c.seconds()).sum();
        }
        scale = duration::solve_pause_scale(analysis, &units, target_s - speech_actual, expressive);
    }

    let (lead, pauses, tail) = duration::pause_layout(analysis, &units, scale, expressive);
    let slices: Vec<&[f32]> = clips.iter().map(|c| c.samples.as_slice()).collect();
    let (mut audio_buf, spans) =
        audio::assemble(&slices, &pauses, lead, tail, SAMPLE_RATE, expressive)?;

    // Check alignment availability ONCE (never spawn/stream PCM per sentence when absent).
    let align_lang = match analysis.language_hint.as_str() {
        "en" | "hi" | "ta" | "ru" => Some(analysis.language_hint.as_str()),
        _ => None,
    };
    let need_align_check = opts.timing != "estimated" && clips.iter().any(|c| c.words.is_none());
    let use_align = need_align_check
        && (opts.timing == "aligned"
            || (opts.timing == "auto" && backend.align_available(false)));

    let mut words: Vec<WordTiming> = Vec::new();
    for (i, (clip, &(start, end))) in clips.iter().zip(spans.iter()).enumerate() {
        check_cancel(cancel)?;
        let lo = clip.unit.token_start;
        let hi = clip.unit.token_end;
        let tokens = &analysis.tokens[lo..hi];
        let part = if let Some(ref raw_w) = clip.words {
            if opts.timing != "estimated" {
                native_timings(
                    tokens,
                    lo,
                    raw_w,
                    start,
                    clip.trim_offset,
                    clip.tempo,
                    end - start,
                    "native",
                )
            } else {
                estimate_timings(tokens, lo, (start, end))
            }
        } else if use_align {
            match backend.align(&clip.samples, SAMPLE_RATE, align_lang) {
                Ok(found) if !found.is_empty() => {
                    native_timings(tokens, lo, &found, start, 0.0, 1.0, end - start, "aligned")
                }
                _ => estimate_timings(tokens, lo, (start, end)),
            }
        } else {
            estimate_timings(tokens, lo, (start, end))
        };
        words.extend(part);
        emit(
            progress,
            "timing",
            0.80 + 0.05 * ((i + 1) as f64 / clips.len().max(1) as f64),
            "Timing words",
        );
    }

    let mut sentence_bounds: HashMap<usize, (f64, f64)> = HashMap::new();
    for (clip, &(s, e)) in clips.iter().zip(spans.iter()) {
        for &sidx in clip.unit.all_sentences() {
            sentence_bounds
                .entry(sidx)
                .and_modify(|(lo_s, hi_s)| {
                    *lo_s = lo_s.min(s);
                    *hi_s = hi_s.max(e);
                })
                .or_insert((s, e));
        }
    }
    let limits: Vec<(f64, f64)> = words
        .iter()
        .map(|w| {
            let sidx = analysis.tokens[w.token_idx].sentence_idx;
            sentence_bounds.get(&sidx).copied().unwrap_or((w.start, w.end))
        })
        .collect();
    words = enforce_quality(&words, Some(&limits), MIN_WORD_SECONDS);

    emit(progress, "voice", 0.86, "Polishing audio");
    check_cancel(cancel)?;
    if expressive {
        audio_buf = audio::apply_word_emphasis(&audio_buf, &words, &analysis.tokens, SAMPLE_RATE, 1.6);
    } else if opts.energy_processing {
        audio_buf = audio::apply_energy(&audio_buf, voice_clean.energy, SAMPLE_RATE)?;
    }
    let lufs = opts
        .loudness
        .unwrap_or_else(|| config::load_settings().loudness_lufs);
    audio_buf = audio::loudnorm_two_pass(&audio_buf, SAMPLE_RATE, lufs, -1.0)?;
    let dur_s = audio_buf.len() as f64 / SAMPLE_RATE as f64;

    let wav = ws.file("voice.wav");
    let mp3 = ws.file("voice.mp3");
    audio::write_wav(&wav, &audio_buf, SAMPLE_RATE)?;
    audio::encode_mp3(&wav, &mp3, "192k")?;
    ws.write_json("words.json", &words)?;
    fs::write(ws.file("captions.srt"), build_srt(analysis, &words))?;
    fs::write(ws.file("captions.vtt"), build_vtt(analysis, &words))?;

    let sentence_spans: Vec<(f64, f64)> = analysis
        .sentences
        .iter()
        .map(|s| sentence_bounds.get(&s.idx).copied().unwrap_or((0.0, 0.0)))
        .collect();
    let (met, note) = target_report(analysis, dur_s, target_opt);
    ws.write_json(
        "project.json",
        &serde_json::json!({
            "script": analysis.text,
            "voice": used_voice,
            "target_seconds": target_opt,
            "speed": speed,
            "pause_scale": scale,
            "duration": dur_s,
            "target_met": met,
            "note": note,
        }),
    )?;
    if analysis.char_count >= 100 && speech_actual > 0.0 {
        let _ = duration::update_calibration(
            &voice_clean.voice_ref(),
            analysis.char_count,
            speech_actual,
            speed.max(0.01),
        );
    }

    emit(progress, "done", 1.0, "Done");
    Ok(SynthesisResult {
        audio_wav: wav,
        audio_mp3: Some(mp3),
        duration: dur_s,
        sample_rate: SAMPLE_RATE,
        words,
        sentence_spans,
        target_seconds: target_opt,
        target_met: met,
        note,
        speed,
        pause_scale: scale,
    })
}

pub fn preview_audio(
    script: &str,
    voice: &VoiceSelection,
    max_sentences: usize,
    backend: &SpeechBackend,
) -> Result<Vec<f32>> {
    let mut voice_clean = voice.clone();
    voice_clean.validate()?;
    let analysis = analyze_script(script);
    if analysis.word_count == 0 {
        return Err(NarraReelError::Script(
            "Your script is empty. Paste or type some text first.".into(),
        ));
    }
    let meta = backend.voice_meta(&voice_clean)?;
    let expressive =
        voice_clean.expressive || voice_clean.emotion_ref.is_some() || analysis.director_tags > 0;
    let units: Vec<SynthUnit> = synthesis_units(&analysis, 60, expressive, 34)
        .into_iter()
        .filter(|u| u.sentence_idx < max_sentences)
        .take(max_sentences)
        .collect();
    let cache = SentenceCache::new(None, true);
    let clips = synthesize_units(
        backend,
        &voice_clean,
        &meta,
        &units,
        Some(&cache),
        expressive,
        0.0,
        1.0,
        None,
        None,
    )?;
    let (_, pauses, _) = duration::pause_layout(&analysis, &units, 1.0, expressive);
    let slices: Vec<&[f32]> = clips.iter().map(|c| c.samples.as_slice()).collect();
    let (out, _) = audio::assemble(&slices, &pauses, 0.05, 0.15, SAMPLE_RATE, expressive)?;
    if expressive {
        Ok(out)
    } else {
        audio::apply_energy(&out, voice_clean.energy, SAMPLE_RATE)
    }
}

// ------------------------------------------------------------------ make video & preview frame

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakeResult {
    pub folder: PathBuf,
    pub video: Option<PathBuf>,
    pub audio_wav: PathBuf,
    pub audio_mp3: PathBuf,
    pub captions_srt: PathBuf,
    pub captions_vtt: PathBuf,
    pub captions_ass: Option<PathBuf>,
    pub words_json: PathBuf,
    pub project_file: PathBuf,
    pub duration: f64,
    pub target_seconds: Option<f64>,
    pub target_met: Option<bool>,
    pub note: Option<String>,
    pub warnings: Vec<String>,
}

pub fn export_name(script: &str, fmt: &str, ext: &str) -> String {
    let mut words = Vec::new();
    for raw in script.to_lowercase().split_whitespace() {
        let word: String = raw
            .chars()
            .filter(|&c| c.is_alphanumeric() || is_combining_mark(c))
            .collect();
        if !word.is_empty() {
            words.push(word);
        }
        if words.len() == 3 {
            break;
        }
    }
    let slug = if words.is_empty() {
        "video".to_string()
    } else {
        words.join("-")
    };
    format!("narrareel_{slug}_{fmt}.{ext}")
}

fn prepare_background(project: &ProjectConfig, ws: &Workspace) -> Result<Option<String>> {
    let bg = &project.background;
    if bg.kind != "image" && bg.kind != "video" {
        return Ok(None);
    }
    let Some(ref path_str) = bg.path else {
        return Err(NarraReelError::Script(format!(
            "Choose a {} file for the background.",
            bg.kind
        )));
    };
    let src = config::expand_tilde(path_str);
    if !src.is_file() {
        return Err(NarraReelError::Script(format!(
            "Background file not found: {}",
            src.display()
        )));
    }
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| format!(".{}", s.to_ascii_lowercase()))
        .unwrap_or_default();
    let allowed: &[&str] = if bg.kind == "image" {
        &[".png", ".jpg", ".jpeg", ".webp", ".bmp"]
    } else {
        &[".mp4", ".mov", ".webm", ".mkv", ".m4v"]
    };
    if !allowed.contains(&ext.as_str()) {
        return Err(NarraReelError::Script(format!(
            "A {} background must be one of: {}.",
            bg.kind,
            allowed.join(", ")
        )));
    }
    let name = format!("bg{ext}");
    let dst = ws.file(&name);
    // Avoid truncating the user's background file to 0 bytes when src and dst are the same file.
    if dst.exists() {
        if let (Ok(cs), Ok(cd)) = (src.canonicalize(), dst.canonicalize()) {
            if cs == cd {
                return Ok(Some(name));
            }
        }
    }
    fs::copy(&src, &dst)?;
    Ok(Some(name))
}

fn narration_key(project: &ProjectConfig, meta: &VoiceMeta, loudness: f64) -> String {
    let payload = serde_json::json!([
        project.script,
        project.voice,
        project.duration,
        loudness,
        meta.engine_version,
        meta.voice_key,
    ]);
    let mut h = Sha256::new();
    h.update(payload.to_string().as_bytes());
    format!("{:x}", h.finalize())
}

pub fn make_video(
    project: &ProjectConfig,
    ws: &Workspace,
    backend: &SpeechBackend,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    cancel: Option<&Arc<AtomicBool>>,
    reuse_audio: bool,
) -> Result<MakeResult> {
    let mut proj = project.clone();
    proj.normalize_and_validate()?;
    let analysis = analyze_script(&proj.script);
    if analysis.word_count == 0 {
        return Err(NarraReelError::Script(
            "Your script is empty. Paste or type some text first.".into(),
        ));
    }
    let fmt = captions::get_format(&proj.format)?;
    if fmt.is_video() && !audio::has_libass() {
        return Err(NarraReelError::DependencyMissing(
            "libass".to_string(),
            "This ffmpeg build cannot draw captions (no libass). Run `narrareel doctor` for help."
                .to_string(),
        ));
    }
    let style = captions::resolve_style(
        &proj.captions.preset,
        Some(&proj.captions.overrides),
        proj.captions.font.as_deref(),
    )?;

    let loudness = proj
        .export
        .loudness_lufs
        .unwrap_or_else(|| config::load_settings().loudness_lufs);
    let meta = backend.voice_meta(&proj.voice)?;
    let nkey = narration_key(&proj, &meta, loudness);

    let stored: serde_json::Value = if reuse_audio && ws.file("project.json").is_file() {
        ws.read_json("project.json").unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::Null
    };

    let (words, duration_s, target_met, note) = if reuse_audio
        && ws.file("voice.wav").is_file()
        && ws.file("voice.mp3").is_file()
        && ws.file("words.json").is_file()
        && stored.get("narration_key").and_then(|v| v.as_str()) == Some(nkey.as_str())
    {
        emit(progress, "voice", 0.65, "Reusing narration");
        let w: Vec<WordTiming> = ws.read_json("words.json")?;
        let (samples, sr) = audio::read_wav(&ws.file("voice.wav"))?;
        let dur_s = samples.len() as f64 / sr.max(1) as f64;
        let met = stored.get("target_met").and_then(|v| v.as_bool());
        let nt = stored
            .get("note")
            .and_then(|v| v.as_str())
            .map(String::from);
        (w, dur_s, met, nt)
    } else {
        let mut voice = proj.voice.clone();
        if let Some(sp) = proj.duration.speed {
            voice.speed = sp;
        }
        let opts = SpeakOptions {
            target_seconds: proj.duration.target_seconds,
            pause_scale: proj.duration.pause_scale,
            plan_option: if proj.duration.option.as_deref() == Some("speed_only") {
                "speed_only".to_string()
            } else {
                "adjust_delivery".to_string()
            },
            loudness: Some(loudness),
            ..SpeakOptions::default()
        };
        let sub_cb = |ev: ProgressEvent| {
            if ev.stage == "done" {
                return;
            }
            if let Some(cb) = progress {
                cb(ProgressEvent {
                    fraction: 0.65 * ev.fraction,
                    ..ev
                });
            }
        };
        let speak_res = speak_analysis(
            &analysis,
            &voice,
            ws,
            &opts,
            backend,
            progress.map(|_| &sub_cb as &(dyn Fn(ProgressEvent) + Sync)),
            cancel,
        )?;
        if let Ok(mut ws_proj) = ws.read_json::<serde_json::Value>("project.json") {
            if let Some(obj) = ws_proj.as_object_mut() {
                obj.insert(
                    "narration_key".to_string(),
                    serde_json::Value::String(nkey.clone()),
                );
                let _ = ws.write_json("project.json", &ws_proj);
            }
        }
        (
            speak_res.words,
            speak_res.duration,
            speak_res.target_met,
            speak_res.note,
        )
    };

    emit(progress, "captions", 0.67, "Building captions");
    let mut warnings = Vec::new();
    let srt_path = ws.file("captions.srt");
    fs::write(&srt_path, build_srt(&analysis, &words))?;
    let vtt_path = ws.file("captions.vtt");
    fs::write(&vtt_path, build_vtt(&analysis, &words))?;

    let mut ass_path = None;
    let mut video_path = None;

    if fmt.is_video() {
        let caps = build_captions(
            &words,
            &analysis,
            &style,
            &fmt,
            proj.captions.keep_emoji,
        )?;
        warnings.extend(caps.warnings);
        let ass_file = ws.file("captions.ass");
        fs::write(&ass_file, &caps.ass)?;
        captions::copy_fonts_for_job(&[&caps.font], &ws.path.join("fonts"))?;
        let bg_file = prepare_background(&proj, ws)?;
        let spec = RenderSpec {
            width: fmt.width.unwrap_or(1080),
            height: fmt.height.unwrap_or(1920),
            fps: proj.export.fps.unwrap_or(fmt.fps),
            duration: duration_s,
            background: proj.background.kind.clone(),
            color: proj.background.color.clone(),
            background_file: bg_file,
            blur: proj.background.blur,
            darken: proj.background.darken,
            container: proj.export.video.clone(),
            quality: proj.export.quality.clone(),
            ass: "captions.ass".to_string(),
            fonts_dir: "fonts".to_string(),
            audio: Some("voice.wav".to_string()),
        };
        let out_name = format!("output.{}", proj.export.video);
        let render_cb = |frac: f64| {
            emit(
                progress,
                "render",
                0.70 + 0.30 * frac,
                &format!("Rendering video ({}%)", (frac * 100.0) as u32),
            );
        };
        let rendered = render(
            &ws.path,
            &spec,
            &out_name,
            progress.map(|_| &render_cb as &(dyn Fn(f64) + Sync)),
            cancel,
        )?;
        ass_path = Some(ass_file);
        video_path = Some(rendered);
    }

    let project_file = ws.write_json("project.narrareel.json", &proj)?;
    emit(progress, "done", 1.0, "Done");

    Ok(MakeResult {
        folder: ws.path.clone(),
        video: video_path,
        audio_wav: ws.file("voice.wav"),
        audio_mp3: ws.file("voice.mp3"),
        captions_srt: srt_path,
        captions_vtt: vtt_path,
        captions_ass: ass_path,
        words_json: ws.file("words.json"),
        project_file,
        duration: duration_s,
        target_seconds: proj.duration.target_seconds,
        target_met,
        note,
        warnings,
    })
}

pub fn preview_frame(
    project: &ProjectConfig,
    at: Option<f64>,
    word_index: Option<usize>,
) -> Result<Vec<u8>> {
    let mut proj = project.clone();
    proj.normalize_and_validate()?;
    let fmt = captions::get_format(&proj.format)?;
    if !fmt.is_video() {
        return Err(NarraReelError::Script(
            "Audio-only exports have no caption preview.".into(),
        ));
    }
    let analysis = analyze_script(&proj.script);
    if analysis.word_count == 0 {
        return Err(NarraReelError::Script(
            "Your script is empty. Paste or type some text first.".into(),
        ));
    }
    let style = captions::resolve_style(
        &proj.captions.preset,
        Some(&proj.captions.overrides),
        proj.captions.font.as_deref(),
    )?;
    let (cps, _) = duration::get_cps(Some(&proj.voice.voice_ref()), &analysis.language_hint);
    let (words, total) = estimate_script_timings(
        &analysis,
        Some(cps),
        proj.duration.speed.unwrap_or(proj.voice.speed),
        proj.duration.pause_scale.unwrap_or(1.0),
    );
    let caps = build_captions(&words, &analysis, &style, &fmt, proj.captions.keep_emoji)?;
    let at_s = if let Some(t) = at {
        if !t.is_finite() || t < 0.0 {
            return Err(NarraReelError::Script(
                "Preview timestamp 'at' must be >= 0.".into(),
            ));
        }
        t
    } else if let Some(chunk) = caps
        .chunks
        .iter()
        .find(|c| c.words.len() >= 2)
        .or_else(|| caps.chunks.first())
    {
        let k = word_index.unwrap_or(1).min(chunk.words.len().saturating_sub(1));
        chunk.words[k].start + 0.04
    } else {
        0.5
    };

    let mut hasher = Sha256::new();
    hasher.update(caps.ass.as_bytes());
    hasher.update(proj.format.as_bytes());
    hasher.update(serde_json::to_string(&proj.background)?.as_bytes());
    hasher.update(format!("{at_s:.3}").as_bytes());
    if matches!(proj.background.kind.as_str(), "image" | "video") {
        if let Some(ref bg_p) = proj.background.path {
            if let Ok(meta) = fs::metadata(config::expand_tilde(bg_p)) {
                hasher.update(meta.len().to_le_bytes());
                if let Ok(mt) = meta
                    .modified()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).map_err(|_| std::io::Error::other("time")))
                {
                    hasher.update(mt.as_nanos().to_le_bytes());
                }
            }
        }
    }
    let key = format!("{:x}", hasher.finalize())[..16].to_string();

    let previews_root = config::cache_dir().join("previews");
    let folder = previews_root.join(&key);
    let out = folder.join("preview.png");
    if !out.is_file() {
        fs::create_dir_all(&folder)?;
        // Render in an isolated per-call temp dir to prevent concurrent write races on Windows.
        let nonce = Uuid::new_v4().simple().to_string();
        let tmp_dir = previews_root.join(format!(".tmp-{key}-{nonce}"));
        fs::create_dir_all(&tmp_dir)?;
        let res = (|| -> Result<Vec<u8>> {
            fs::write(tmp_dir.join("captions.ass"), &caps.ass)?;
            captions::copy_fonts_for_job(&[&caps.font], &tmp_dir.join("fonts"))?;
            let ws = Workspace::new(tmp_dir.clone())?;
            let (bg_type, bg_color, bg_file) = match proj.background.kind.as_str() {
                "image" | "video" => (
                    proj.background.kind.clone(),
                    proj.background.color.clone(),
                    prepare_background(&proj, &ws)?,
                ),
                "transparent" => ("solid".to_string(), "#5A6270".to_string(), None),
                _ => (
                    proj.background.kind.clone(),
                    proj.background.color.clone(),
                    None,
                ),
            };
            let spec = RenderSpec {
                width: fmt.width.unwrap_or(1080),
                height: fmt.height.unwrap_or(1920),
                fps: fmt.fps,
                duration: total,
                background: bg_type,
                color: bg_color,
                background_file: bg_file,
                blur: proj.background.blur,
                darken: proj.background.darken,
                ..RenderSpec::default()
            };
            let tmp_png = render_frame(&tmp_dir, &spec, at_s, "preview.png")?;
            let bytes = fs::read(&tmp_png)?;
            let _ = fs::rename(&tmp_png, &out);
            Ok(bytes)
        })();
        let _ = fs::remove_dir_all(&tmp_dir);
        return res;
    }
    Ok(fs::read(out)?)
}
