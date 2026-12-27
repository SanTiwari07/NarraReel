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
