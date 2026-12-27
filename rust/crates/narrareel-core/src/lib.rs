pub mod analyze;
pub mod audio;
pub mod captions;
pub mod config;
pub mod director;
pub mod duration;
pub mod emotion_refs;
pub mod error;
pub mod models;
pub mod pipeline;
pub mod render;
pub mod timing;
pub mod voices;
pub mod worker;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
