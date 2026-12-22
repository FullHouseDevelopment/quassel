"""Produce a clean whisper_impl.rs for local-transcribe-core."""
from pathlib import Path

root = Path(__file__).resolve().parents[3]
legacy = root / "legacy/quassel-0.2/src-tauri/src/commands.rs"
out = Path(__file__).resolve().parent.parent / "src/engines/whisper_impl.rs"

leg = legacy.read_text(encoding="utf-8").splitlines()

header = """use crate::progress::ProgressSink;
use futures_util::StreamExt;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::ZipArchive;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

"""


def lineno(name: str) -> int:
    return next(i for i, l in enumerate(leg) if l.startswith(name))


def slice_lines(start: int, end: int) -> list[str]:
    return leg[start:end]


def strip_meta(lines: list[str]) -> list[str]:
    out: list[str] = []
    for line in lines:
        if "#[tauri::command]" in line:
            continue
        if line.strip().startswith("#[cfg(any(target_os"):
            continue
        out.append(line)
    return out


def extract_inner() -> list[str]:
    body: list[str] = []
    started = False
    skip_state_block = False
    brace_depth = 0
    for line in leg[1290:1528]:
        stripped = line.strip()
        if stripped.startswith("let base = Path::new"):
            started = True
            body.append(line)
            continue
        if not started:
            continue
        if "last_result" in line or "LastResultState" in line:
            continue
        if "let mut state = last_result" in line:
            skip_state_block = True
            brace_depth = 0
            if body and "trotz Exit" in body[-1]:
                body.append("                return Ok(text);")
            continue
        if skip_state_block:
            if "return Ok(text)" in line:
                skip_state_block = False
            continue
        if "*state = Some(LastResult" in line or "LastResult {" in line:
            continue
        if stripped.startswith("text:") and "whisper_local" in "\n".join(body[-6:]):
            continue
        if (stripped.startswith("source:") or stripped.startswith("status:")) and any(
            "whisper_local" in b for b in body[-8:]
        ):
            continue
        body.append(line)
    return [
        "async fn transcribe_audio_local_inner(",
        "    wav_path: String,",
        "    whisper_path: String,",
        "    model_name: Option<String>,",
        "    language: Option<String>,",
        ") -> Result<String, String> {",
    ] + body


emit_helper = """
fn emit_progress(sink: &dyn ProgressSink, stage: &str, loaded: u64, total: Option<u64>) {
    crate::progress::emit_progress(sink, stage, loaded, total);
}
"""

tail_api = """
pub fn managed_whisper_root(data_root: &Path) -> PathBuf {
    data_root.join("whisper")
}

pub fn resolve_whisper_path(data_root: &Path, configured: &str) -> Result<String, String> {
    let managed = data_root.join("whisper");
    std::fs::create_dir_all(&managed).map_err(|e| e.to_string())?;
    let managed_str = managed.to_string_lossy().to_string();
    let managed_status = detect_whisper(managed_str.clone())?;
    let managed_ok = managed_status.get("found").and_then(|v| v.as_bool()).unwrap_or(false)
        || managed_status.get("execFound").and_then(|v| v.as_bool()).unwrap_or(false);
    if managed_ok {
        return Ok(managed_str);
    }
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let p = Path::new(trimmed);
        if p.exists() && p.is_dir() {
            let status = detect_whisper(trimmed.to_string())?;
            let ok = status.get("found").and_then(|v| v.as_bool()).unwrap_or(false)
                || status.get("execFound").and_then(|v| v.as_bool()).unwrap_or(false);
            if ok {
                return Ok(trimmed.to_string());
            }
        }
    }
    Ok(managed_str)
}

pub async fn manage_whisper(
    data_root: &Path,
    sink: Arc<dyn ProgressSink>,
    action: String,
    model_filename: Option<String>,
    configured_path: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = managed_whisper_root(data_root);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let path_str = root.to_string_lossy().to_string();
    let _configured = configured_path.unwrap_or_default();
    match action.as_str() {
        "install" | "change_model" => {
            let model = validate_model_filename(model_filename.as_deref().unwrap_or("ggml-base.bin"))?;
            let status = detect_whisper(path_str.clone())?;
            let exec_found = status.get("execFound").and_then(|v| v.as_bool()).unwrap_or(false);
            if action == "change_model" && !exec_found {
                return Err("Whisper nicht installiert".into());
            }
            if !exec_found {
                download_and_install_whisper(sink.clone(), path_str.clone()).await?;
            }
            remove_all_models(&root).await?;
            download_whisper_model(sink, path_str.clone(), model.to_string()).await?;
            let model_stem = model.trim_end_matches(".bin");
            let result = detect_whisper(path_str.clone())?;
            Ok(serde_json::json!({
                "installed": true,
                "path": path_str,
                "model": model,
                "modelName": model_stem,
                "status": result,
                "installedRelease": read_whisper_manifest(&root).map(|m| m.release_tag),
            }))
        }
        _ => Err(format!("Aktion {} — nutze Service-API", action)),
    }
}

pub async fn transcribe_audio_local(
    data_root: &Path,
    audio_path: String,
    whisper_path: String,
    model_name: Option<String>,
    language: Option<String>,
) -> Result<String, String> {
    let converted = needs_conversion(&audio_path);
    let wav_path = if converted {
        convert_audio_to_wav(audio_path.clone()).await?
    } else {
        audio_path.clone()
    };
    let whisper_dir = resolve_whisper_path(data_root, &whisper_path)?;
    let result = transcribe_audio_local_inner(wav_path.clone(), whisper_dir.clone(), model_name, language).await;
    for p in whisper_sidecar_txt_paths_to_remove(&wav_path, Path::new(&whisper_dir)) {
        let _ = tokio::fs::remove_file(&p).await;
    }
    if converted {
        let _ = tokio::fs::remove_file(Path::new(&wav_path)).await;
    }
    result
}
"""

utils_end = lineno("/// Löscht eine Aufnahme")
convert_start = lineno("pub async fn convert_audio_to_wav")
convert_end = lineno("pub async fn transcribe_audio")
collect_start = lineno("fn collect_whisper_models")
collect_end = lineno("/// Standard-Installationsordner")
detect_start = lineno("pub fn detect_whisper(whisper_path")
detect_end = lineno("pub fn detect_whisper(_whisper_path")
manifest_start = lineno("const PROGRESS_EVENT")
resolve_app_start = lineno("pub(crate) fn resolve_whisper_path(app:")
download_start = lineno("/// Lädt whisper.cpp von GitHub")
download_end = 918  # mobile stub
model_start = next(
    i
    for i, l in enumerate(leg)
    if l.startswith("pub async fn download_whisper_model") and "window" in leg[i + 1]
)
model_end = next(
    i
    for i, l in enumerate(leg)
    if i > model_start and l.strip().startswith("#[cfg(any(target_os = \"android\"")
)
validate_start = lineno("fn validate_model_filename")
validate_end = lineno("/// Whisper verwalten")
parts: list[str] = []
parts.append(header.rstrip())
parts.extend(slice_lines(lineno("fn whisper_exec_names"), utils_end))
parts.append("")
needs_start = lineno("fn needs_conversion")
needs_end = lineno("/// Ziel-Fenster")
parts.extend(slice_lines(needs_start, needs_end))
parts.extend(strip_meta(slice_lines(convert_start, convert_end)))
parts.append("")
parts.extend(slice_lines(collect_start, collect_end))
parts.append("")
parts.extend(slice_lines(detect_start, detect_end))
parts.append("")
parts.extend(slice_lines(manifest_start, resolve_app_start))
parts.append(emit_helper.strip())
parts.append("")
parts.extend(strip_meta(slice_lines(download_start + 2, download_end)))  # skip doc comment dup
# fix download signature
for i, l in enumerate(parts):
    if l.startswith("pub async fn download_and_install_whisper"):
        parts[i + 1] = "    sink: Arc<dyn ProgressSink>,"
        break
parts.extend(strip_meta(slice_lines(model_start, model_end)))
for i, l in enumerate(parts):
    if l.startswith("pub async fn download_whisper_model"):
        parts[i + 1] = "    sink: Arc<dyn ProgressSink>,"
        break
parts.extend(slice_lines(validate_start, validate_end))
parts.append("")
parts.extend(extract_inner())
parts.append("")
parts.append(tail_api.strip())

text = "\n".join(parts)
text = text.replace("emit_progress(&window", "emit_progress(sink.as_ref()")
text = text.replace("emit_progress(window", "emit_progress(sink.as_ref()")
text = text.replace("window: tauri::Window", "sink: Arc<dyn ProgressSink>")
text = text.replace("&window", "sink.as_ref()")

out.write_text(text + "\n", encoding="utf-8")
print("wrote", out, "lines", len(parts))