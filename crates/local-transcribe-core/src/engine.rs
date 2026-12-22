use crate::progress::ProgressSink;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

pub const ENGINE_WHISPER: &str = "whisper";
pub const ENGINE_SHERPA: &str = "sherpa";

#[async_trait::async_trait]
pub trait TranscriptionEngine: Send + Sync {
    fn id(&self) -> &'static str;

    fn detect(&self, install_root: &Path) -> Result<Value, String>;

    async fn install(
        &self,
        data_root: &Path,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String>;

    async fn update_runtime(
        &self,
        data_root: &Path,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String>;

    async fn transcribe(
        &self,
        data_root: &Path,
        wav_path: &str,
        model_id: &str,
        language: Option<&str>,
    ) -> Result<String, String>;
}