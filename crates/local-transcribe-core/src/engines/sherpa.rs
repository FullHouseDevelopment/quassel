//! Sherpa-ONNX / Parakeet — Binary-Install und Offline-Transkription.
use crate::engine::TranscriptionEngine;
use crate::progress::{emit_progress, ProgressSink};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::ZipArchive;

const MANIFEST: &str = ".local-transcribe-sherpa.json";

pub struct SherpaEngine;

fn sherpa_root(data_root: &Path) -> PathBuf {
    data_root.join("sherpa")
}

fn sherpa_assets() -> Vec<&'static str> {
    if cfg!(target_os = "windows") {
        vec![
            "sherpa-onnx-v1.10.46-win-x64-shared-cuda.tar.bz2",
            "sherpa-onnx-win-x64-shared-cpu.tar.bz2",
        ]
    } else if cfg!(target_os = "macos") {
        vec!["sherpa-onnx-v1.10.46-osx-universal2-shared.tar.bz2"]
    } else {
        vec!["sherpa-onnx-v1.10.46-linux-x64-shared-cpu.tar.bz2"]
    }
}

fn find_exe(base: &Path) -> Option<PathBuf> {
    const NAMES: &[&str] = if cfg!(target_os = "windows") {
        &["sherpa-onnx-offline.exe", "sherpa-onnx.exe"]
    } else {
        &["sherpa-onnx-offline", "sherpa-onnx"]
    };
    for name in NAMES {
        let direct = base.join(name);
        if direct.is_file() {
            return Some(direct);
        }
        if let Ok(entries) = std::fs::read_dir(base) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find_exe(&p) {
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}

async fn fetch_release_asset() -> Result<(String, String), String> {
    let api = "https://api.github.com/repos/k2-fsa/sherpa-onnx/releases/latest";
    let client = reqwest::Client::builder()
        .user_agent("local-transcribe/0.3")
        .build()
        .map_err(|e| e.to_string())?;
    let release: Value = client
        .get(api)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let assets = release
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or("Keine Sherpa Release-Assets")?;
    for want in sherpa_assets() {
        if let Some(a) = assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(want)) {
            let url = a
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .ok_or("Download-URL fehlt")?;
            return Ok((want.to_string(), url.to_string()));
        }
    }
    Err("Kein passendes Sherpa-Binary für diese Plattform gefunden".into())
}

impl SherpaEngine {
    async fn install_runtime(
        base: &Path,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<(), String> {
        std::fs::create_dir_all(base).map_err(|e| e.to_string())?;
        if find_exe(base).is_some() {
            return Ok(());
        }
        emit_progress(sink.as_ref(), "release", 0, None);
        let (_name, url) = fetch_release_asset().await?;
        let client = reqwest::Client::new();
        let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
        let total = resp.content_length();
        emit_progress(sink.as_ref(), "download", 0, total);
        let mut stream = resp.bytes_stream();
        let mut bytes = Vec::new();
        let mut loaded = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            loaded += chunk.len() as u64;
            bytes.extend_from_slice(&chunk);
            emit_progress(sink.as_ref(), "download", loaded, total);
        }
        emit_progress(sink.as_ref(), "extract", 0, None);
        if url.ends_with(".zip") {
            let tmp = std::env::temp_dir().join("lt_sherpa.zip");
            tokio::fs::write(&tmp, &bytes).await.map_err(|e| e.to_string())?;
            let file = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
            ZipArchive::new(file)
                .map_err(|e| e.to_string())?
                .extract(base)
                .map_err(|e| e.to_string())?;
        } else {
            return Err("Sherpa-Archivformat auf dieser Plattform: bitte ZIP-Release verwenden oder manuell entpacken".into());
        }
        if find_exe(base).is_none() {
            return Err("Sherpa-Binary nach Install nicht gefunden".into());
        }
        let manifest = json!({ "installed_at": loaded });
        tokio::fs::write(base.join(MANIFEST), manifest.to_string())
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn install_parakeet_model(
        base: &Path,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<PathBuf, String> {
        let models = base.join("models").join(model_id);
        std::fs::create_dir_all(&models).map_err(|e| e.to_string())?;
        let url = format!(
            "https://huggingface.co/NeMo/parakeet-tdt-0.6b-v3/resolve/main/{}",
            if model_id.contains("int8") {
                "parakeet-tdt-0.6b-v3-en-int8.onnx"
            } else {
                "parakeet-tdt-0.6b-v3-en.onnx"
            }
        );
        let client = reqwest::Client::new();
        let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
        let total = resp.content_length();
        emit_progress(sink.as_ref(), "download", 0, total);
        let mut stream = resp.bytes_stream();
        let mut bytes = Vec::new();
        let mut loaded = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            loaded += chunk.len() as u64;
            bytes.extend_from_slice(&chunk);
            emit_progress(sink.as_ref(), "download", loaded, total);
        }
        let dest = models.join("model.onnx");
        tokio::fs::write(&dest, &bytes).await.map_err(|e| e.to_string())?;
        Ok(dest)
    }
}

#[async_trait::async_trait]
impl TranscriptionEngine for SherpaEngine {
    fn id(&self) -> &'static str {
        "sherpa"
    }

    fn detect(&self, install_root: &Path) -> Result<Value, String> {
        let exe = find_exe(install_root);
        let models_ok = install_root.join("models").is_dir();
        Ok(json!({
            "found": exe.is_some() && models_ok,
            "execFound": exe.is_some(),
            "execPath": exe.map(|p| p.to_string_lossy().to_string()),
        }))
    }

    async fn install(
        &self,
        data_root: &Path,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        let base = sherpa_root(data_root);
        Self::install_runtime(&base, sink.clone()).await?;
        Self::install_parakeet_model(&base, model_id, sink).await?;
        self.detect(&base)
    }

    async fn update_runtime(
        &self,
        data_root: &Path,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<Value, String> {
        let base = sherpa_root(data_root);
        Self::install_runtime(&base, sink).await?;
        self.detect(&base)
    }

    async fn transcribe(
        &self,
        data_root: &Path,
        wav_path: &str,
        model_id: &str,
        _language: Option<&str>,
    ) -> Result<String, String> {
        let base = sherpa_root(data_root);
        let exe = find_exe(&base).ok_or("Sherpa nicht installiert")?;
        let model_dir = base.join("models").join(model_id);
        let onnx = model_dir.join("model.onnx");
        if !onnx.is_file() {
            return Err(format!("Modell fehlt: {}", onnx.display()));
        }
        let out = std::process::Command::new(exe)
            .arg("--tokens").arg(model_dir.join("tokens.txt"))
            .arg("--parakeet-tdt-model").arg(&onnx)
            .arg(wav_path)
            .output()
            .map_err(|e| format!("Sherpa Ausführung: {}", e))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}