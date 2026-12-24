use crate::catalog::Catalog;
use crate::engine::normalize_model_id;
use crate::hardware::HardwareProfile;
use crate::progress::ProgressSink;
use crate::recommend::{recommend_for_profile, Recommendations};
use crate::registry::EngineRegistry;
use crate::runtime_updates;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct LocalTranscribeService {
    data_root: PathBuf,
    registry: EngineRegistry,
    catalog: Catalog,
}

impl LocalTranscribeService {
    pub fn new(data_root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&data_root).map_err(|e| e.to_string())?;
        match crate::legacy_migration::migrate_legacy_whisper_layout(&data_root) {
            Ok(report) if report.merged_from_legacy || report.removed_legacy_dir => {
                log::info!(
                    "Whisper Legacy-Migration: merged={}, removed_legacy={}",
                    report.merged_from_legacy,
                    report.removed_legacy_dir
                );
            }
            Ok(_) => {}
            Err(e) => log::warn!("Whisper Legacy-Migration übersprungen: {}", e),
        }
        Ok(Self {
            data_root,
            registry: EngineRegistry::default(),
            catalog: Catalog::builtin()?,
        })
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn hardware_profile(&self) -> HardwareProfile {
        HardwareProfile::detect()
    }

    pub fn recommend(&self) -> Recommendations {
        let profile = self.hardware_profile();
        recommend_for_profile(&self.catalog, &profile)
    }

    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    pub async fn status(
        &self,
        engine_id: &str,
        configured_path: Option<&str>,
    ) -> Result<Value, String> {
        let engine = self
            .registry
            .get(engine_id)
            .ok_or_else(|| format!("Unbekannte Engine: {}", engine_id))?;
        let root = self.engine_install_root(engine_id, configured_path)?;
        engine.detect(&root)
    }

    pub async fn install(
        &self,
        engine_id: &str,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        crate::ffmpeg_runtime::ensure_ffmpeg(&self.data_root, Some(sink.clone())).await?;
        let engine = self
            .registry
            .get(engine_id)
            .ok_or_else(|| format!("Unbekannte Engine: {}", engine_id))?;
        let model_id = normalize_model_id(engine_id, model_id);
        engine.install(&self.data_root, &model_id, sink).await
    }

    pub async fn update_runtime(
        &self,
        engine_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        let engine = self
            .registry
            .get(engine_id)
            .ok_or_else(|| format!("Unbekannte Engine: {}", engine_id))?;
        engine.update_runtime(&self.data_root, sink).await
    }

    pub async fn transcribe(
        &self,
        engine_id: &str,
        wav_path: &str,
        model_id: &str,
        language: Option<&str>,
        configured_path: Option<&str>,
    ) -> Result<String, String> {
        let engine = self
            .registry
            .get(engine_id)
            .ok_or_else(|| format!("Unbekannte Engine: {}", engine_id))?;
        let _root = self.engine_install_root(engine_id, configured_path)?;
        let model_id = normalize_model_id(engine_id, model_id);
        let ffmpeg =
            crate::ffmpeg_runtime::ensure_ffmpeg(&self.data_root, None).await?;
        let (prepared, cleanup) = crate::audio::prepare_transcription_audio(
            wav_path.to_string(),
            &ffmpeg,
        )
        .await?;
        let result = engine
            .transcribe(&self.data_root, &prepared, &model_id, language)
            .await;
        if cleanup {
            let _ = tokio::fs::remove_file(&prepared).await;
        }
        result
    }

    pub async fn check_runtime_updates(&self, engine_id: &str) -> Result<Value, String> {
        runtime_updates::check_engine_update(engine_id, &self.data_root).await
    }

    pub fn ffmpeg_status(&self) -> Value {
        crate::ffmpeg_runtime::ffmpeg_status(&self.data_root)
    }

    pub async fn manage(
        &self,
        engine_id: &str,
        action: &str,
        model_filename: Option<&str>,
        configured_path: Option<&str>,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        if action == "install" || action == "change_model" {
            crate::ffmpeg_runtime::ensure_ffmpeg(&self.data_root, Some(sink.clone())).await?;
        }
        match engine_id {
            crate::engine::ENGINE_WHISPER => {
                crate::engines::whisper_impl::manage_whisper(
                    &self.data_root,
                    sink,
                    action.to_string(),
                    model_filename.map(String::from),
                    configured_path.map(String::from),
                )
                .await
            }
            crate::engine::ENGINE_SHERPA => {
                crate::engines::sherpa::manage_sherpa(
                    &self.data_root,
                    sink,
                    action.to_string(),
                    model_filename.map(String::from),
                    configured_path.map(String::from),
                )
                .await
            }
            _ => Err(format!(
                "manage() für Engine {} nicht unterstützt",
                engine_id
            )),
        }
    }

    fn engine_install_root(
        &self,
        engine_id: &str,
        configured: Option<&str>,
    ) -> Result<PathBuf, String> {
        let configured = configured.unwrap_or("");
        match engine_id {
            crate::engine::ENGINE_WHISPER => {
                let s = crate::engines::resolve_whisper_path(&self.data_root, configured)?;
                Ok(PathBuf::from(s))
            }
            crate::engine::ENGINE_SHERPA => {
                Ok(self.data_root.join("sherpa"))
            }
            _ => Err(format!("Unbekannte Engine: {}", engine_id)),
        }
    }
}