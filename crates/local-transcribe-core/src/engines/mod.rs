pub mod sherpa;
mod whisper_adapter;
#[path = "whisper_impl.rs"]
pub mod whisper_impl;

pub use sherpa::SherpaEngine;
pub use whisper_adapter::WhisperEngineAdapter;
pub use whisper_impl::{
    detect_whisper, fetch_latest_whisper_release, read_whisper_manifest, resolve_whisper_path,
};