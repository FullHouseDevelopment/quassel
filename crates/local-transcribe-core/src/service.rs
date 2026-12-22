use crate::catalog::Catalog;
use crate::engine::TranscriptionEngine;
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
        let engine = self
            .registry
            .get(engine_id)
            .ok_or_else(|| format!("Unbekannte Engine: {}", engine_id))?;
        engine.install(&self.data_root, model_id, sink).await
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
        engine
            .transcribe(&self.data_root, wav_path, model_id, language)
            .await
    }

    pub async fn check_runtime_updates(&self, engine_id: &str) -> Result<Value, String> {
        runtime_updates::check_engine_update(engine_id, &self.data_root).await
    }

    pub async fn manage(
        &self,
        engine_id: &str,
        action: &str,
        model_filename: Option<&str>,
        configured_path: Option<&str>,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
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