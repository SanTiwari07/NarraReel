use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 8765;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub ffmpeg: Option<String>,
    pub ffprobe: Option<String>,
    pub device: String,
    pub host: String,
    pub port: u16,
    pub token: Option<String>,
    pub keep_jobs: usize,
    pub loudness_lufs: f64,
    pub ollama_host: String,
    pub ollama_model: String,
    pub ollama_voice: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ffmpeg: None,
            ffprobe: None,
            device: "auto".to_string(),
            host: DEFAULT_HOST.to_string(),
            port: DEFAULT_PORT,
            token: None,
            keep_jobs: 20,
            loudness_lufs: -14.0,
            ollama_host: "http://localhost:11434".to_string(),
            ollama_model: "phonon".to_string(),
            ollama_voice: "default".to_string(),
        }
    }
}

pub fn user_home() -> PathBuf {
    if let Ok(h) = env::var("USERPROFILE") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    if let Ok(h) = env::var("HOME") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    PathBuf::from(".")
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return user_home().join(rest);
    }
    if raw == "~" {
        return user_home();
    }
    PathBuf::from(raw)
}

pub fn home_dir() -> PathBuf {
    if let Ok(v) = env::var("NARRAREEL_HOME") {
        if !v.trim().is_empty() {
            return expand_tilde(v.trim());
        }
    }
    user_home().join(".narrareel")
}

pub fn storage_file() -> PathBuf {
    home_dir().join("storage.json")
}

pub fn chosen_dir() -> Option<PathBuf> {
    if let Ok(v) = env::var("NARRAREEL_MODEL_DIR") {
        if !v.trim().is_empty() {
            return Some(expand_tilde(v.trim()));
        }
    }
    let text = fs::read_to_string(storage_file()).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let dir = val.get("model_dir")?.as_str()?;
    if dir.trim().is_empty() {
        None
    } else {
        Some(expand_tilde(dir.trim()))
    }
}

pub fn data_dir() -> PathBuf {
    chosen_dir().unwrap_or_else(home_dir)
}

fn ensure_sub(name: &str) -> PathBuf {
    let p = data_dir().join(name);
    let _ = fs::create_dir_all(&p);
    p
}

pub fn models_dir() -> PathBuf {
    ensure_sub("models")
}

pub fn voices_dir() -> PathBuf {
    ensure_sub("voices")
}

pub fn cache_dir() -> PathBuf {
    ensure_sub("cache")
}

pub fn jobs_dir() -> PathBuf {
    ensure_sub("jobs")
}

pub fn uploads_dir() -> PathBuf {
    ensure_sub("uploads")
}

pub fn user_fonts_dir() -> PathBuf {
    let p = data_dir().join("fonts").join("user");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn user_presets_dir() -> PathBuf {
    let p = data_dir().join("presets").join("user");
    let _ = fs::create_dir_all(&p);
    p
}

/// Locate the repository / package root containing `narrareel/presets` and `narrareel/assets`.
pub fn repo_root() -> PathBuf {
    if let Ok(v) = env::var("NARRAREEL_ROOT") {
        let p = PathBuf::from(v);
        if p.join("narrareel").is_dir() {
            return p;
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("narrareel").join("presets").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("narrareel").join("presets").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

pub fn package_dir() -> PathBuf {
    repo_root().join("narrareel")
}

pub fn presets_dir() -> PathBuf {
    package_dir().join("presets")
}

pub fn assets_dir() -> PathBuf {
    package_dir().join("assets")
}

pub fn static_ui_dir() -> PathBuf {
    package_dir().join("server").join("static")
}

/// Find the Python interpreter that hosts ML dependencies (Chatterbox, Qwen, Edge, Whisper).
pub fn find_python() -> Option<PathBuf> {
    if let Ok(v) = env::var("NARRAREEL_PYTHON") {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    let root = repo_root();
    let candidates = [
        root.join("venv").join("Scripts").join("python.exe"),
        root.join(".venv").join("Scripts").join("python.exe"),
        root.join("venv").join("bin").join("python"),
        root.join(".venv").join("bin").join("python"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    for name in ["python.exe", "python3", "python"] {
        if let Some(found) = find_on_path(name) {
            return Some(found);
        }
    }
    None
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        if !name.to_ascii_lowercase().ends_with(".exe") {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

pub fn is_subpath(child: &Path, parent: &Path) -> bool {
    match (child.canonicalize(), parent.canonicalize()) {
        (Ok(c), Ok(p)) => c.starts_with(&p),
        _ => false,
    }
}

pub fn load_settings() -> Settings {
    let mut s = Settings::default();
    let cfg_path = home_dir().join("config.toml");
    let tbl: toml::Table = fs::read_to_string(cfg_path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default();

    let pick_str = |env_key: &str, toml_key: &str| -> Option<String> {
        if let Ok(v) = env::var(env_key) {
            if !v.is_empty() {
                return Some(v);
            }
        }
        tbl.get(toml_key)
            .and_then(|v| v.as_str().map(|x| x.to_string()))
    };

    if let Some(v) = pick_str("NARRAREEL_FFMPEG", "ffmpeg") {
        s.ffmpeg = Some(v);
    }
    if let Some(v) = pick_str("NARRAREEL_FFPROBE", "ffprobe") {
        s.ffprobe = Some(v);
    }
    if let Some(v) = pick_str("NARRAREEL_DEVICE", "device") {
        s.device = v;
    }
    if let Some(v) = pick_str("NARRAREEL_HOST", "host") {
        s.host = v;
    }
    let env_non_empty = |k: &str| env::var(k).ok().filter(|v| !v.is_empty());

    if let Some(v) = env_non_empty("NARRAREEL_PORT") {
        if let Ok(p) = v.parse::<u16>() {
            if p >= 1 {
                s.port = p;
            }
        }
    } else if let Some(p) = tbl.get("port").and_then(|v| v.as_integer()) {
        if (1..=65535).contains(&p) {
            s.port = p as u16;
        }
    }
    if let Some(v) = pick_str("NARRAREEL_TOKEN", "token") {
        s.token = Some(v);
    }
    if let Some(v) = env_non_empty("NARRAREEL_KEEP_JOBS") {
        if let Ok(k) = v.parse::<usize>() {
            s.keep_jobs = k;
        }
    } else if let Some(k) = tbl.get("keep_jobs").and_then(|v| v.as_integer()) {
        if k >= 0 {
            s.keep_jobs = k as usize;
        }
    }
    if let Some(v) = env_non_empty("NARRAREEL_LUFS") {
        if let Ok(l) = v.parse::<f64>() {
            if l.is_finite() {
                s.loudness_lufs = l;
            }
        }
    } else if let Some(l) = tbl
        .get("loudness_lufs")
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
    {
        if l.is_finite() {
            s.loudness_lufs = l;
        }
    }
    if let Some(v) = pick_str("NARRAREEL_OLLAMA_HOST", "ollama_host") {
        s.ollama_host = v.trim().trim_end_matches('/').to_string();
    }
    if let Some(v) = pick_str("NARRAREEL_OLLAMA_MODEL", "ollama_model") {
        s.ollama_model = v.trim().to_string();
    }
    if let Some(v) = pick_str("NARRAREEL_OLLAMA_VOICE", "ollama_voice") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            s.ollama_voice = trimmed.to_string();
        }
    }
    s
}
