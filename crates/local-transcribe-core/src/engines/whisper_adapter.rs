use crate::engine::TranscriptionEngine;
use crate::engines::whisper_impl::{
    detect_whisper, download_and_install_whisper, manage_whisper, prune_whisper_binaries_keep_models,
    read_whisper_manifest, resolve_whisper_path, transcribe_audio_local,
};
use crate::progress::ProgressSink;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

pub struct WhisperEngineAdapter;

#[async_trait::async_trait]
impl TranscriptionEngine for WhisperEngineAdapter {
    fn id(&self) -> &'static str {
        "whisper"
    }

    fn detect(&self, install_root: &Path) -> Result<Value, String> {
        detect_whisper(install_root.to_string_lossy().to_string())
    }

    async fn install(
        &self,
        data_root: &Path,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        manage_whisper(
            data_root,
            sink,
            "install".to_string(),
            Some(model_id.to_string()),
            None,
        )
        .await
    }

    async fn update_runtime(
        &self,
        data_root: &Path,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        let root = data_root.join("whisper");
        let path_str = resolve_whisper_path(data_root, "")?;
        let exec_found = detect_whisper(path_str.clone())?
            .get("execFound")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !exec_found {
            download_and_install_whisper(sink.clone(), path_str.clone()).await?;
        } else {
            prune_whisper_binaries_keep_models(&root).await?;
            download_and_install_whisper(sink, path_str).await?;
        }
        let status = detect_whisper(root.to_string_lossy().to_string())?;
        Ok(json!({
            "installed": status.get("found").and_then(|v| v.as_bool()).unwrap_or(false),
            "status": status,
            "installedRelease": read_whisper_manifest(&root).map(|m| m.release_tag),
        }))
    }

    async fn transcribe(
        &self,
        data_root: &Path,
        wav_path: &str,
        model_id: &str,
        language: Option<&str>,
    ) -> Result<String, String> {
        let model_stem = model_id.trim_end_matches(".bin");
        transcribe_audio_local(
            data_root,
            wav_path.to_string(),
            String::new(),
            Some(model_stem.to_string()),
            language.map(|s| s.to_string()),
        )
        .await
    }
}