//! Sherpa-ONNX / Parakeet — Binary-Install und Offline-Transkription.
use crate::engine::{normalize_model_id, TranscriptionEngine, ENGINE_SHERPA};
use crate::progress::{emit_progress, ProgressSink};
use bzip2::read::BzDecoder;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tar::Archive;
use zip::ZipArchive;

const MANIFEST: &str = ".local-transcribe-sherpa.json";

pub struct SherpaEngine;

fn sherpa_root(data_root: &Path) -> PathBuf {
    data_root.join("sherpa")
}

fn sherpa_platform_tokens() -> (&'static str, &'static str) {
    if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            ("windows", "arm64")
        } else if cfg!(target_pointer_width = "64") {
            ("windows", "x64")
        } else {
            ("windows", "x86")
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            ("macos", "arm64")
        } else {
            ("macos", "x64")
        }
    } else if cfg!(target_arch = "aarch64") {
        ("linux", "arm64")
    } else {
        ("linux", "x64")
    }
}

fn sherpa_asset_matches(name: &str, os_part: &str, arch_part: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("sherpa-onnx") {
        return false;
    }
    if !lower.ends_with(".tar.bz2") && !lower.ends_with(".zip") {
        return false;
    }
    if !lower.contains("shared") {
        return false;
    }
    if lower.contains("cuda") {
        return false;
    }
    if !lower.contains(os_part) {
        return false;
    }
    if arch_part == "x64" {
        lower.contains("x64") || lower.contains("universal2")
    } else if arch_part == "arm64" {
        lower.contains("arm64") || lower.contains("universal2")
    } else {
        lower.contains(arch_part)
    }
}

fn pick_sherpa_release_asset(assets: &[Value]) -> Result<(String, String), String> {
    let (os_part, arch_part) = sherpa_platform_tokens();
    let mut picked: Option<(String, String, u8)> = None;
    for a in assets {
        let Some(name) = a.get("name").and_then(|n| n.as_str()) else {
            continue;
        };
        if !sherpa_asset_matches(name, os_part, arch_part) {
            continue;
        }
        let url = match a.get("browser_download_url").and_then(|u| u.as_str()) {
            Some(u) => u.to_string(),
            None => continue,
        };
        // Prefer CPU-ish names, then nightly (current upstream naming).
        let score = if name.to_ascii_lowercase().contains("cpu") {
            2u8
        } else if name.contains("nightly") {
            1
        } else {
            0
        };
        if picked.as_ref().map(|p| score > p.2).unwrap_or(true) {
            picked = Some((name.to_string(), url, score));
        }
    }
    picked
        .map(|(n, u, _)| (n, u))
        .ok_or_else(|| {
            format!(
                "Kein passendes Sherpa-Binary für diese Plattform gefunden (gesucht: {}-{}-shared)",
                os_part, arch_part
            )
        })
}

/// NeMo Parakeet TDT is an offline transducer (encoder/decoder/joiner + tokens).
fn parakeet_transducer_ready(model_dir: &Path) -> bool {
    model_dir.join("tokens.txt").is_file() && transducer_encoder_path(model_dir).is_some()
}

fn transducer_encoder_path(model_dir: &Path) -> Option<PathBuf> {
    for name in ["encoder.int8.onnx", "encoder.onnx"] {
        let p = model_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn transducer_decoder_path(model_dir: &Path) -> Option<PathBuf> {
    for name in ["decoder.int8.onnx", "decoder.onnx"] {
        let p = model_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn transducer_joiner_path(model_dir: &Path) -> Option<PathBuf> {
    for name in ["joiner.int8.onnx", "joiner.onnx"] {
        let p = model_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// CLI flags must use `--key=value` (sherpa-onnx parse-options).
pub fn build_sherpa_offline_args(model_dir: &Path, wav_path: &str) -> Result<Vec<String>, String> {
    let tokens = model_dir.join("tokens.txt");
    if !tokens.is_file() {
        return Err(format!("tokens.txt fehlt: {}", tokens.display()));
    }
    let encoder = transducer_encoder_path(model_dir)
        .ok_or_else(|| format!("encoder ONNX fehlt in {}", model_dir.display()))?;
    let decoder = transducer_decoder_path(model_dir)
        .ok_or_else(|| format!("decoder ONNX fehlt in {}", model_dir.display()))?;
    let joiner = transducer_joiner_path(model_dir)
        .ok_or_else(|| format!("joiner ONNX fehlt in {}", model_dir.display()))?;

    fn kv(flag: &str, path: &Path) -> String {
        format!("{}={}", flag, path.display())
    }

    Ok(vec![
        kv("--tokens", &tokens),
        kv("--encoder", &encoder),
        kv("--decoder", &decoder),
        kv("--joiner", &joiner),
        "--num-threads=2".to_string(),
        "--decoding-method=greedy_search".to_string(),
        wav_path.to_string(),
    ])
}

/// `sherpa-onnx-offline` writes one JSON object per utterance to stdout.
pub fn parse_sherpa_offline_stdout(stdout: &str) -> Result<String, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("Sherpa lieferte keine Ausgabe".into());
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if let Some(t) = v.get("text").and_then(|t| t.as_str()) {
            return Ok(t.trim().to_string());
        }
    }
    for line in trimmed.lines().rev() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let Some(t) = v.get("text").and_then(|t| t.as_str()) {
                return Ok(t.trim().to_string());
            }
        }
    }
    Err(format!(
        "Sherpa-Ausgabe konnte nicht gelesen werden: {}",
        trimmed.chars().take(200).collect::<String>()
    ))
}

fn list_installed_models(base: &Path) -> Vec<String> {
    let models_dir = base.join("models");
    let Ok(entries) = std::fs::read_dir(&models_dir) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for e in entries.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        if parakeet_transducer_ready(&e.path()) {
            if let Some(name) = e.file_name().to_str() {
                ids.push(name.to_string());
            }
        }
    }
    ids.sort();
    ids
}

pub fn sherpa_detect(base: &Path) -> Result<Value, String> {
    let exe = find_exe(base);
    let models = list_installed_models(base);
    let exec_found = exe.is_some();
    let found = exec_found && !models.is_empty();
    let error_msg = if found {
        None
    } else if !exec_found {
        Some("Sherpa-Binary nicht installiert")
    } else {
        Some("Kein Parakeet-Modell installiert")
    };
    Ok(json!({
        "found": found,
        "execFound": exec_found,
        "execPath": exe.map(|p| p.to_string_lossy().to_string()),
        "models": models,
        "error": error_msg,
    }))
}

async fn remove_all_sherpa_models(base: &Path) -> Result<(), String> {
    let models_dir = base.join("models");
    if !models_dir.exists() {
        return Ok(());
    }
    tokio::fs::remove_dir_all(&models_dir)
        .await
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&models_dir).map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn manage_sherpa(
    data_root: &Path,
    sink: Arc<dyn ProgressSink>,
    action: String,
    model_filename: Option<String>,
    _configured_path: Option<String>,
) -> Result<Value, String> {
    let base = sherpa_root(data_root);
    let path_str = base.to_string_lossy().to_string();
    match action.as_str() {
        "status" | "resolve" => {
            let status = sherpa_detect(&base)?;
            let installed = status
                .get("found")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let model = status
                .get("models")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_str())
                .map(String::from);
            Ok(json!({
                "installed": installed,
                "path": path_str,
                "model": model,
                "status": status,
            }))
        }
        "uninstall" => {
            if base.exists() {
                tokio::fs::remove_dir_all(&base)
                    .await
                    .map_err(|e| format!("Deinstallation fehlgeschlagen: {}", e))?;
            }
            Ok(json!({
                "installed": false,
                "found": false,
                "path": path_str,
            }))
        }
        "install" | "change_model" => {
            let model_id = model_filename
                .filter(|s| !s.is_empty())
                .ok_or("Modell-ID fehlt")?;
            let status = sherpa_detect(&base)?;
            let exec_found = status
                .get("execFound")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if action == "change_model" && !exec_found {
                return Err("Sherpa nicht installiert".into());
            }
            SherpaEngine::install_runtime(&base, sink.clone()).await?;
            if action == "change_model" {
                remove_all_sherpa_models(&base).await?;
            }
            SherpaEngine::install_parakeet_model(&base, &model_id, sink).await?;
            let status = sherpa_detect(&base)?;
            Ok(json!({
                "installed": true,
                "path": path_str,
                "model": model_id,
                "modelName": model_id,
                "status": status,
            }))
        }
        other => Err(format!("Unbekannte Sherpa-Aktion: {}", other)),
    }
}

#[cfg(windows)]
fn hide_subprocess_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn hide_subprocess_console(_cmd: &mut std::process::Command) {}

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
    pick_sherpa_release_asset(assets)
}

fn extract_archive(bytes: &[u8], base: &Path, url: &str) -> Result<(), String> {
    if url.ends_with(".zip") {
        let file = Cursor::new(bytes);
        ZipArchive::new(file)
            .map_err(|e| e.to_string())?
            .extract(base)
            .map_err(|e| e.to_string())
    } else if url.ends_with(".tar.bz2") {
        let decoder = BzDecoder::new(bytes);
        Archive::new(decoder)
            .unpack(base)
            .map_err(|e| e.to_string())
    } else {
        Err(format!(
            "Sherpa-Archivformat nicht unterstützt: {}",
            url.rsplit('/').next().unwrap_or(url)
        ))
    }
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
        extract_archive(&bytes, base, &url)?;
        if find_exe(base).is_none() {
            return Err("Sherpa-Binary nach Install nicht gefunden".into());
        }
        let manifest = json!({ "installed_at": loaded });
        tokio::fs::write(base.join(MANIFEST), manifest.to_string())
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn parakeet_bundle_url(model_id: &str) -> Option<&'static str> {
        let id = normalize_model_id(ENGINE_SHERPA, model_id);
        if id.contains("parakeet") {
            Some("https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2")
        } else {
            None
        }
    }

    fn resolve_model_dir(base: &Path, model_id: &str) -> PathBuf {
        let primary = base.join("models").join(model_id);
        if parakeet_transducer_ready(&primary) {
            return primary;
        }
        let legacy = base.join("models").join(format!("{model_id}.bin"));
        if parakeet_transducer_ready(&legacy) {
            return legacy;
        }
        primary
    }

    fn finalize_parakeet_model_dir(model_dir: &Path) -> Result<(), String> {
        if parakeet_transducer_ready(model_dir)
            && transducer_decoder_path(model_dir).is_some()
            && transducer_joiner_path(model_dir).is_some()
        {
            return Ok(());
        }
        let mut found: std::collections::HashMap<String, PathBuf> =
            std::collections::HashMap::new();
        fn walk(
            dir: &Path,
            found: &mut std::collections::HashMap<String, PathBuf>,
        ) -> Result<(), String> {
            for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                let e = e.map_err(|e| e.to_string())?;
                let p = e.path();
                if p.is_dir() {
                    walk(&p, found)?;
                } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name == "tokens.txt"
                        || name == "encoder.int8.onnx"
                        || name == "decoder.int8.onnx"
                        || name == "joiner.int8.onnx"
                        || name == "encoder.onnx"
                        || name == "decoder.onnx"
                        || name == "joiner.onnx"
                    {
                        found.entry(name.to_string()).or_insert(p);
                    }
                }
            }
            Ok(())
        }
        walk(model_dir, &mut found)?;
        for name in [
            "tokens.txt",
            "encoder.int8.onnx",
            "decoder.int8.onnx",
            "joiner.int8.onnx",
        ] {
            let Some(src) = found.get(name) else {
                continue;
            };
            let dest = model_dir.join(name);
            if !dest.is_file() {
                std::fs::copy(src, &dest).map_err(|e| e.to_string())?;
            }
        }
        if !parakeet_transducer_ready(model_dir) {
            return Err(
                "Parakeet-Paket unvollständig (encoder/decoder/joiner/tokens fehlen). Bitte Modell erneut installieren.".into(),
            );
        }
        Ok(())
    }

    async fn install_parakeet_model(
        base: &Path,
        model_id: &str,
        sink: Arc<dyn ProgressSink>,
    ) -> Result<PathBuf, String> {
        let model_id = normalize_model_id(ENGINE_SHERPA, model_id);
        let models = base.join("models").join(&model_id);
        std::fs::create_dir_all(&models).map_err(|e| e.to_string())?;
        if parakeet_transducer_ready(&models) {
            return Ok(models);
        }

        let url = Self::parakeet_bundle_url(&model_id)
            .ok_or("Kein Parakeet-Modelpaket für diese Modell-ID konfiguriert")?;
        let client = reqwest::Client::builder()
            .user_agent("local-transcribe/0.3")
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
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
        extract_archive(&bytes, &models, url)?;
        Self::finalize_parakeet_model_dir(&models)?;
        Ok(models)
    }
}

#[async_trait::async_trait]
impl TranscriptionEngine for SherpaEngine {
    fn id(&self) -> &'static str {
        "sherpa"
    }

    fn detect(&self, install_root: &Path) -> Result<Value, String> {
        sherpa_detect(install_root)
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
        let status = self.detect(&base)?;
        let path_str = base.to_string_lossy().to_string();
        Ok(json!({
            "installed": true,
            "path": path_str,
            "model": model_id,
            "modelName": model_id,
            "status": status,
        }))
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
        let model_id = normalize_model_id(ENGINE_SHERPA, model_id);
        let base = sherpa_root(data_root);
        let exe = find_exe(&base).ok_or("Sherpa nicht installiert")?;
        let model_dir = Self::resolve_model_dir(&base, &model_id);
        if !parakeet_transducer_ready(&model_dir) {
            return Err(
                "Parakeet-Modell unvollständig (Transducer-Dateien fehlen). Unter Einstellungen „Modell ändern“ oder neu installieren.".into(),
            );
        }
        let args = build_sherpa_offline_args(&model_dir, wav_path)?;
        let exe_dir = exe
            .parent()
            .ok_or_else(|| "Sherpa-Binary ohne Verzeichnis".to_string())?;
        let mut cmd = std::process::Command::new(&exe);
        cmd.current_dir(exe_dir);
        cmd.args(&args);
        hide_subprocess_console(&mut cmd);
        let out = cmd
            .output()
            .map_err(|e| format!("Sherpa Ausführung: {}", e))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            return Err(if stderr.trim().is_empty() {
                stdout.to_string()
            } else {
                stderr.to_string()
            });
        }
        parse_sherpa_offline_stdout(&String::from_utf8_lossy(&out.stdout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn sherpa_offline_args_use_key_value_format() {
        let dir = std::env::temp_dir().join("quassel-sherpa-args-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in [
            "tokens.txt",
            "encoder.int8.onnx",
            "decoder.int8.onnx",
            "joiner.int8.onnx",
        ] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let wav = r"C:\test\foo.wav";
        let args = build_sherpa_offline_args(&dir, wav).unwrap();
        assert!(args[0].starts_with("--tokens="));
        assert!(args[1].starts_with("--encoder="));
        assert!(!args.iter().any(|a| a == "--tokens"));
        assert!(args.iter().any(|a| a == "--decoding-method=greedy_search"));
        assert_eq!(args.last().unwrap(), wav);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_stdout_json_text() {
        let sample = r#"{"text": "hello world.", "tokens": []}"#;
        assert_eq!(parse_sherpa_offline_stdout(sample).unwrap(), "hello world.");
    }

    #[test]
    fn parakeet_ready_requires_tokens_and_encoder() {
        let dir = std::env::temp_dir().join("quassel-sherpa-ready-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(!parakeet_transducer_ready(&dir));
        fs::write(dir.join("tokens.txt"), b"t").unwrap();
        assert!(!parakeet_transducer_ready(&dir));
        fs::write(dir.join("encoder.int8.onnx"), b"e").unwrap();
        assert!(parakeet_transducer_ready(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Run with: `cargo test -p local-transcribe-core sherpa_live_smoke -- --ignored --nocapture`
    /// Env: `QUASSEL_SHERPA_EXE`, `QUASSEL_SHERPA_MODEL_DIR`, `QUASSEL_SHERPA_WAV`
    #[test]
    #[ignore]
    fn sherpa_live_smoke() {
        let exe = std::env::var("QUASSEL_SHERPA_EXE").expect("QUASSEL_SHERPA_EXE");
        let model_dir = PathBuf::from(std::env::var("QUASSEL_SHERPA_MODEL_DIR").expect("QUASSEL_SHERPA_MODEL_DIR"));
        let wav = std::env::var("QUASSEL_SHERPA_WAV").expect("QUASSEL_SHERPA_WAV");
        assert!(parakeet_transducer_ready(&model_dir));
        let args = build_sherpa_offline_args(&model_dir, &wav).unwrap();
        let exe_path = PathBuf::from(&exe);
        let out = std::process::Command::new(&exe_path)
            .current_dir(exe_path.parent().unwrap())
            .args(&args)
            .output()
            .expect("spawn sherpa");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = parse_sherpa_offline_stdout(&String::from_utf8_lossy(&out.stdout)).unwrap();
        assert!(!text.is_empty(), "empty transcript");
        eprintln!("transcript: {text}");
    }

    /// `QUASSEL_DATA_ROOT` = …/local-transcribe, `QUASSEL_SHERPA_WAV`, model id via `QUASSEL_SHERPA_MODEL` (default parakeet-tdt-0.6b-en-int8)
    #[tokio::test]
    #[ignore]
    async fn sherpa_engine_transcribe_smoke() {
        let data_root = PathBuf::from(std::env::var("QUASSEL_DATA_ROOT").expect("QUASSEL_DATA_ROOT"));
        let wav = std::env::var("QUASSEL_SHERPA_WAV").expect("QUASSEL_SHERPA_WAV");
        let model_id = std::env::var("QUASSEL_SHERPA_MODEL")
            .unwrap_or_else(|_| "parakeet-tdt-0.6b-en-int8".to_string());
        let engine = SherpaEngine;
        let text = engine
            .transcribe(&data_root, &wav, &model_id, None)
            .await
            .expect("transcribe");
        assert!(!text.is_empty());
        eprintln!("engine transcript: {text}");
    }
}