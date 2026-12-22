//! ffmpeg-Runtime unter `{data_root}/ffmpeg` (wie Whisper/Sherpa).

use crate::progress::{emit_progress, ProgressSink};
use bzip2::read::BzDecoder;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tar::Archive;
use zip::ZipArchive;

const MANIFEST: &str = ".local-transcribe-ffmpeg.json";

pub fn ffmpeg_root(data_root: &Path) -> PathBuf {
    data_root.join("ffmpeg")
}

fn exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

fn find_in_tree(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let bin = dir.join("bin").join(name);
    if bin.is_file() {
        return Some(bin);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(hit) = find_in_tree(&p, name, depth.saturating_sub(1)) {
                return Some(hit);
            }
        }
    }
    None
}

pub fn find_bundled_ffmpeg(data_root: &Path) -> Option<PathBuf> {
    let root = ffmpeg_root(data_root);
    if !root.exists() {
        return None;
    }
    find_in_tree(&root, exe_name(), 5)
}

fn path_ffmpeg_works() -> Option<PathBuf> {
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .map(|_| PathBuf::from("ffmpeg"))
}

pub fn resolve_ffmpeg_executable(data_root: &Path) -> Option<PathBuf> {
    find_bundled_ffmpeg(data_root).or_else(path_ffmpeg_works)
}

pub fn ffmpeg_status(data_root: &Path) -> Value {
    let bundled = find_bundled_ffmpeg(data_root);
    let path = bundled
        .clone()
        .or_else(path_ffmpeg_works)
        .map(|p| p.to_string_lossy().to_string());
    let installed = path.is_some();
    json!({
        "installed": installed,
        "bundled": bundled.is_some(),
        "path": path,
        "installDir": ffmpeg_root(data_root).to_string_lossy(),
    })
}

fn platform_asset() -> Result<(&'static str, &'static str), String> {
    if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            Ok((
                "ffmpeg-master-latest-winarm64-gpl.zip",
                "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-winarm64-gpl.zip",
            ))
        } else {
            Ok((
                "ffmpeg-master-latest-win64-gpl.zip",
                "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            ))
        }
    } else if cfg!(target_os = "macos") {
        Ok((
            "ffmpeg-macos.zip",
            "https://evermeet.cx/ffmpeg/getrelease/zip",
        ))
    } else if cfg!(target_arch = "aarch64") {
        Ok((
            "ffmpeg-master-latest-linuxarm64-gpl.tar.xz",
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.tar.xz",
        ))
    } else {
        Ok((
            "ffmpeg-master-latest-linux64-gpl.tar.xz",
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz",
        ))
    }
}

fn extract_archive(bytes: &[u8], base: &Path, url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        let file = Cursor::new(bytes);
        ZipArchive::new(file)
            .map_err(|e| e.to_string())?
            .extract(base)
            .map_err(|e| e.to_string())
    } else if lower.ends_with(".tar.xz") {
        let dec = xz2::read::XzDecoder::new(bytes);
        Archive::new(dec)
            .unpack(base)
            .map_err(|e| e.to_string())
    } else if lower.ends_with(".tar.bz2") {
        let dec = BzDecoder::new(bytes);
        Archive::new(dec)
            .unpack(base)
            .map_err(|e| e.to_string())
    } else {
        Err(format!("Unbekanntes ffmpeg-Archiv: {url}"))
    }
}

#[cfg(unix)]
fn mark_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn mark_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

async fn download_url(
    url: &str,
    sink: Option<&dyn ProgressSink>,
) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .user_agent("local-transcribe/0.3")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("ffmpeg-Download fehlgeschlagen (HTTP {})", resp.status()));
    }
    let total = resp.content_length();
    if let Some(s) = sink {
        emit_progress(s, "ffmpeg-download", 0, total);
    }
    let mut stream = resp.bytes_stream();
    let mut bytes = Vec::new();
    let mut loaded = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        loaded += chunk.len() as u64;
        bytes.extend_from_slice(&chunk);
        if let Some(s) = sink {
            emit_progress(s, "ffmpeg-download", loaded, total);
        }
    }
    Ok(bytes)
}

pub async fn install_ffmpeg(
    data_root: &Path,
    sink: Option<Arc<dyn ProgressSink>>,
) -> Result<PathBuf, String> {
    if let Some(p) = find_bundled_ffmpeg(data_root) {
        return Ok(p);
    }
    let root = ffmpeg_root(data_root);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;

    let (_name, url) = platform_asset()?;
    if let Some(s) = sink.as_deref() {
        emit_progress(s, "ffmpeg", 0, None);
    }
    let bytes = download_url(url, sink.as_deref()).await?;
    if let Some(s) = sink.as_deref() {
        emit_progress(s, "ffmpeg-extract", 0, None);
    }
    extract_archive(&bytes, &root, url)?;
    if let Some(exe) = find_bundled_ffmpeg(data_root) {
        mark_executable(&exe)?;
        let manifest = json!({ "url": url, "bytes": bytes.len() });
        tokio::fs::write(root.join(MANIFEST), manifest.to_string())
            .await
            .map_err(|e| e.to_string())?;
        return Ok(exe);
    }
    Err("ffmpeg nach Installation nicht gefunden".into())
}

pub async fn ensure_ffmpeg(
    data_root: &Path,
    sink: Option<Arc<dyn ProgressSink>>,
) -> Result<PathBuf, String> {
    if let Some(p) = find_bundled_ffmpeg(data_root) {
        return Ok(p);
    }
    install_ffmpeg(data_root, sink).await
}