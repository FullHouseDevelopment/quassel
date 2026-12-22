from pathlib import Path

legacy = Path(__file__).resolve().parents[3] / "legacy/quassel-0.2/src-tauri/src/commands.rs"
src = Path(__file__).resolve().parent.parent / "src/engines/whisper_legacy_source.rs"
out = Path(__file__).resolve().parent.parent / "src/engines/whisper_impl.rs"

if not src.exists():
    src.write_text(legacy.read_text(encoding="utf-8"), encoding="utf-8")

text = src.read_text(encoding="utf-8")
lines = text.splitlines()

def extract_fn(name: str) -> list[str]:
    out_lines = []
    capturing = False
    depth = 0
    for i, line in enumerate(lines):
        if not capturing:
            if line.startswith(f"fn {name}") or line.startswith(f"pub fn {name}") or line.startswith(f"async fn {name}") or line.startswith(f"pub async fn {name}"):
                if "#[cfg(any(target_os" in lines[i - 1] if i else "":
                    continue
                # skip mobile stub (next duplicate with cfg android)
                capturing = True
                depth = 0
        if capturing:
            if line.strip().startswith("#[cfg(any(target_os") and "android" in line:
                break
            out_lines.append(line)
            depth += line.count("{") - line.count("}")
            if depth <= 0 and "{" in "".join(out_lines):
                break
    return out_lines

chunks = []
# header utils: lines 12-165 approx - manual slice
start_utils = next(i for i, l in enumerate(lines) if "fn whisper_exec_names" in l)
end_utils = next(i for i, l in enumerate(lines) if l.startswith("/// Löscht eine Aufnahme"))
chunks.extend(lines[start_utils:end_utils])

# convert_audio
start_c = next(i for i, l in enumerate(lines) if l.startswith("pub async fn convert_audio_to_wav"))
end_c = start_c
depth = 0
for j in range(start_c, len(lines)):
    depth += lines[j].count("{") - lines[j].count("}")
    end_c = j
    if depth <= 0 and j > start_c:
        break
chunks.extend(lines[start_c : end_c + 1])

# collect_whisper through transcribe inner - slice by line numbers from known file
start_w = next(i for i, l in enumerate(lines) if l.startswith("fn collect_whisper_models"))
start_inner = next(i for i, l in enumerate(lines) if l.startswith("async fn transcribe_audio_local_inner"))
end_inner = start_inner
depth = 0
for j in range(start_inner, len(lines)):
    depth += lines[j].count("{") - lines[j].count("}")
    end_inner = j
    if depth <= 0 and j > start_inner:
        break

chunks.extend(lines[start_w : start_inner])
chunks.extend(lines[start_inner : end_inner + 1])

header = """use crate::progress::ProgressSink;
use futures_util::StreamExt;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::ZipArchive;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

"""

body = "\n".join(chunks)
body = body.replace("window: tauri::Window", "sink: Arc<dyn ProgressSink>")
body = body.replace("&window", "sink.as_ref()")
old_emit = """fn emit_progress(window: &tauri::Window, stage: &str, loaded: u64, total: Option<u64>) {
    let percent = total.map(|t| if t > 0 { (loaded as f64 / t as f64 * 100.0) as u32 } else { 0 });
    let _ = window.emit(
        PROGRESS_EVENT,
        serde_json::json!({
            "stage": stage,
            "loaded": loaded,
            "total": total,
            "percent": percent
        }),
    );
}"""
body = body.replace(old_emit, "")

# Add emit_progress helper
body += """

fn emit_progress(sink: &dyn ProgressSink, stage: &str, loaded: u64, total: Option<u64>) {
    crate::progress::emit_progress(sink, stage, loaded, total);
}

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
    let configured = configured_path.unwrap_or_default();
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

# Strip tauri attrs and mobile-only
clean = []
skip = False
depth = 0
for line in body.splitlines():
    if "#[tauri::command]" in line:
        continue
    if "#[cfg(any(target_os = \"android\"" in line or "#[cfg(any(target_os = \"ios\"" in line:
        skip = True
        depth = 0
        continue
    if skip:
        depth += line.count("{") - line.count("}")
        if depth <= 0:
            skip = False
        continue
    if "State<'_, LastResultState>" in line or "LastResult {" in line or "last_result.write()" in line:
        continue
    clean.append(line)

out.write_text(header + "\n".join(clean), encoding="utf-8")
print("wrote", out, "lines", len(clean))