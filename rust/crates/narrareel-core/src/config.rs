use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 8765;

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
