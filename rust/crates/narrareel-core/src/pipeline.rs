use crate::analyze::{analyze_script, is_combining_mark, synthesis_units, SynthUnit};
use crate::audio::{self, SAMPLE_RATE};
use crate::captions::{self, build_captions, build_srt};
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
