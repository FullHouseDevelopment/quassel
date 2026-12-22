use crate::progress::ProgressSink;
use futures_util::StreamExt;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::ZipArchive;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
fn whisper_exec_names() -> Vec<&'static str> {
    if cfg!(target_os = "windows") {
        vec!["whisper.exe", "whisper-cli.exe", "main.exe", "stream.exe"]
    } else {
        vec!["whisper", "whisper-cli", "main", "stream"]
    }
}

/// Unterordner mit whisper.exe / whisper-cli (max. Tiefe 5 — Release-Zips mit Zwischenordnern).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn find_whisper_exe_dir(base: &Path, depth: u32) -> Option<PathBuf> {
    if depth > 5 {
        return None;
    }
    let preferred = ["whisper.exe", "whisper-cli.exe", "whisper", "whisper-cli", "main.exe", "main"];
    let entries: Vec<_> = std::fs::read_dir(base).ok()?.flatten().collect();
    for name in &preferred {
        for e in &entries {
            let p = e.path();
            if p.is_file() {
                let fname = p.file_name()?.to_string_lossy().to_lowercase();
                let n = (*name).to_lowercase();
                if fname == n || (n.ends_with(".exe") && fname == n.trim_end_matches(".exe")) {
                    return p.parent().map(PathBuf::from);
                }
            }
        }
    }
    for e in &entries {
        let p = e.path();
        if p.is_dir() {
            if let Some(found) = find_whisper_exe_dir(&p, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Prüft ob ein Befehl (whisper/main) im System-PATH verfügbar ist
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn find_whisper_in_path() -> Option<&'static str> {
    for name in &["whisper", "whisper-cli", "main"] {
        let mut cmd = std::process::Command::new(name);
        cmd.arg("--help");
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let ok = cmd
            .output()
            .ok()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            return Some(name);
        }
    }
    None
}

const CONVERTIBLE_EXT: [&str; 7] = [".mp3", ".m4a", ".aac", ".ogg", ".opus", ".webm", ".flac"];

fn truncate_for_log(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars).collect();
        format!("{}… [+{} Zeichen]", head, count.saturating_sub(max_chars))
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn unique_path_vec(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        let key = p.to_string_lossy().to_lowercase();
        if seen.insert(key) {
            out.push(p);
        }
    }
    out
}

/// Mögliche Pfade für whisper.cpp `-otxt` (je nach Version: neben WAV oder im Arbeitsverzeichnis).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn whisper_txt_candidate_paths(wav_path: &Path, work_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.push(wav_path.with_extension("wav.txt"));
    if let Some(wd) = work_dir {
        if let Some(name) = wav_path.file_name() {
            v.push(wd.join(name).with_extension("wav.txt"));
            if let Some(stem) = wav_path.file_stem().and_then(|s| s.to_str()) {
                v.push(wd.join(format!("{}.txt", stem)));
            }
        }
    }
    unique_path_vec(v)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn whisper_txt_path_from_stderr(stderr: &str) -> Option<PathBuf> {
    for line in stderr.lines() {
        if let Some(idx) = line.find("saving output to '") {
            let rest = &line[idx + "saving output to '".len()..];
            if let Some(end) = rest.find('\'') {
                return Some(PathBuf::from(&rest[..end]));
            }
        }
    }
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn read_whisper_transcript_from_candidates(
    candidates: &[PathBuf],
) -> Option<(String, PathBuf)> {
    for p in candidates {
        if p.exists() {
            if let Ok(s) = tokio::fs::read_to_string(p).await {
                let t = s.trim().to_string();
                if !t.is_empty() {
                    return Some((t, p.clone()));
                }
            }
        }
    }
    None
}

/// Alle `.wav.txt`/`…txt`-Nebenprodukte entfernen (wie `read`, aber ohne stderr).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn whisper_sidecar_txt_paths_to_remove(wav_path: &str, whisper_base: &Path) -> Vec<PathBuf> {
    let mut exec_path: Option<PathBuf> = None;
    for name in whisper_exec_names() {
        let p = whisper_base.join(name);
        if p.exists() && p.is_file() {
            exec_path = Some(p);
            break;
        }
    }
    let work_dir = exec_path.as_ref().and_then(|p| p.parent().map(PathBuf::from));
    let run_dir = work_dir.as_ref().map(|p| p.as_path()).unwrap_or(whisper_base);
    let wav_in = Path::new(wav_path.trim());
    let wav_canon = wav_in
        .canonicalize()
        .unwrap_or_else(|_| wav_in.to_path_buf());
    whisper_txt_candidate_paths(&wav_canon, Some(run_dir))
}


fn needs_conversion(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| format!(".{}", s.to_lowercase()))
        .unwrap_or_default();
    CONVERTIBLE_EXT.contains(&ext.as_str())
}

pub async fn convert_audio_to_wav(source_path: String) -> Result<String, String> {

    let source = Path::new(&source_path);
    if !source.exists() {
        return Err(format!("Datei nicht gefunden: {}", source_path));
    }

    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("wav") {
        return Ok(source_path);
    }

    let ext_lower = format!(".{}", ext.to_lowercase());
    if !CONVERTIBLE_EXT.contains(&ext_lower.as_str()) {
        return Err(format!(
            "Format .{} nicht unterstützt. Unterstützt: mp3, m4a, ogg, opus, webm, flac",
            ext
        ));
    }

    let temp_dir = std::env::temp_dir();
    let temp_wav = temp_dir.join(format!("quassel_convert_{}.wav", std::process::id()));
    let temp_wav_str = temp_wav.to_string_lossy().to_string();

    // ffmpeg -i input -ar 16000 -ac 1 output.wav
    let args = [
        "-i",
        &source_path,
        "-ar",
        "16000",
        "-ac",
        "1",
        "-y",
        &temp_wav_str,
    ];

    // Shell-Aufruf - benötigt shell:allow-execute mit ffmpeg
    // Da wir aus Rust aufrufen, nutzen wir std::process::Command
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(&args);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = cmd.output().map_err(|e| format!("ffmpeg nicht gefunden oder Fehler: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let exit = output.status.code().unwrap_or(-1);
        let err_line = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty() && !l.trim().starts_with("frame="));
        let err_msg = err_line
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if !stderr.is_empty() {
                    stderr.trim().to_string()
                } else if !stdout.is_empty() {
                    stdout.trim().to_string()
                } else {
                    format!("ffmpeg beendete mit Exit-Code {} (keine Meldung)", exit)
                }
            });
        log::error!("ffmpeg stderr: {}", stderr);
        return Err(format!("ffmpeg Fehler: {}", err_msg));
    }

    if !temp_wav.exists() {
        return Err("Konvertierung fehlgeschlagen".into());
    }

    Ok(temp_wav_str)
}

/// Transkribiert Audio-Datei via API

fn collect_whisper_models(roots: &[PathBuf]) -> Vec<String> {
    let mut models: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for base in roots {
        let model_dirs = [
            base.to_path_buf(),
            base.join("models"),
            base.join("whisper-large-v3"),
            base.join("whisper-large-v2"),
        ];
        for dir in &model_dirs {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_file() && path.extension().map(|x| x == "bin").unwrap_or(false) {
                        if let Some(name) = path.file_name() {
                            let s = name.to_string_lossy().to_string();
                            if seen.insert(s.clone()) {
                                models.push(s);
                            }
                        }
                    }
                }
            }
        }
        if base.is_dir() {
            if let Ok(entries) = std::fs::read_dir(base) {
                for e in entries.flatten() {
                    let sub = e.path();
                    if !sub.is_dir() {
                        continue;
                    }
                    if let Ok(sub_entries) = std::fs::read_dir(&sub) {
                        for se in sub_entries.flatten() {
                            let path = se.path();
                            if path.is_file()
                                && path.extension().map(|x| x == "bin").unwrap_or(false)
                            {
                                if let Some(name) = path.file_name() {
                                    let s = name.to_string_lossy().to_string();
                                    if seen.insert(s.clone()) {
                                        models.push(s);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    models
}


pub fn detect_whisper(whisper_path: String) -> Result<serde_json::Value, String> {
    let base = Path::new(whisper_path.trim());
    if !base.exists() || !base.is_dir() {
        return Ok(serde_json::json!({
            "found": false,
            "execFound": false,
            "error": "Ordner nicht gefunden oder kein Verzeichnis"
        }));
    }

    let exe_dir = find_whisper_exe_dir(base, 0).unwrap_or_else(|| base.to_path_buf());

    let mut exec_path: Option<PathBuf> = None;
    for name in whisper_exec_names() {
        let p = exe_dir.join(name);
        if p.exists() && p.is_file() {
            exec_path = Some(p);
            break;
        }
    }

    let exec_from_path: Option<String> = if exec_path.is_none() {
        find_whisper_in_path().map(|s| s.to_string())
    } else {
        None
    };

    let exec_found = exec_path.is_some() || exec_from_path.is_some();
    let models = collect_whisper_models(&[base.to_path_buf(), exe_dir]);
    let found = exec_found && !models.is_empty();
    let exec_path_str = exec_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| exec_from_path.clone());
    let error_msg = if found {
        None
    } else if !exec_found {
        Some("whisper.exe nicht gefunden (Ordner oder PATH)")
    } else {
        Some("Kein ggml-*.bin Modell – bitte herunterladen")
    };
    Ok(serde_json::json!({
        "found": found,
        "execFound": exec_found,
        "execPath": exec_path_str,
        "effectivePath": if exec_found && exe_dir != base {
            exe_dir.to_string_lossy().to_string()
        } else {
            serde_json::Value::Null
        },
        "models": models,
        "error": error_msg
    }))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]

const PROGRESS_EVENT: &str = "whisper-download-progress";
const WHISPER_MANIFEST_FILE: &str = ".quassel-whisper.json";

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(serde::Serialize, serde::Deserialize)]
struct WhisperInstallManifest {
    release_tag: String,
    #[serde(default)]
    asset_name: String,
    installed_at: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn whisper_manifest_path(root: &Path) -> PathBuf {
    root.join(WHISPER_MANIFEST_FILE)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn read_whisper_manifest(root: &Path) -> Option<WhisperInstallManifest> {
    let p = whisper_manifest_path(root);
    let raw = std::fs::read_to_string(&p).ok()?;
    serde_json::from_str(&raw).ok()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn write_whisper_manifest(root: &Path, release_tag: &str, asset_name: &str) -> Result<(), String> {
    let m = WhisperInstallManifest {
        release_tag: release_tag.to_string(),
        asset_name: asset_name.to_string(),
        installed_at: chrono_lite_rfc3339(),
    };
    let p = whisper_manifest_path(root);
    let json = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(&p, json).map_err(|e| e.to_string())
}

/// Minimal RFC3339 ohne extra Dependency (UTC).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn chrono_lite_rfc3339() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}Z", secs)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn whisper_asset_name_candidates() -> Vec<&'static str> {
    if cfg!(target_os = "windows") {
        if cfg!(target_pointer_width = "64") {
            if cfg!(target_arch = "aarch64") {
                vec![
                    "whisper-bin-arm64.zip",
                    "whisper-bin-x64.zip",
                    "whisper-bin-Win64.zip",
                ]
            } else {
                vec!["whisper-bin-x64.zip", "whisper-bin-Win64.zip"]
            }
        } else {
            vec!["whisper-bin-Win32.zip", "whisper-bin-x86.zip"]
        }
    } else if cfg!(target_os = "macos") {
        vec![
            "whisper-bin-universal.zip",
            "whisper-bin-macos-universal.zip",
        ]
    } else if cfg!(target_arch = "aarch64") {
        vec![
            "whisper-bin-arm64.zip",
            "whisper-bin-aarch64.zip",
            "whisper-bin-x86_64.zip",
        ]
    } else if cfg!(target_arch = "x86_64") {
        vec!["whisper-bin-x86_64.zip", "whisper-bin-x64.zip"]
    } else {
        vec!["whisper-bin-x86_64.zip"]
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn pick_whisper_release_asset(
    assets: &[serde_json::Value],
) -> Result<(String, String), String> {
    let names = whisper_asset_name_candidates();
    for want in &names {
        if let Some(a) = assets.iter().find(|a| {
            a.get("name")
                .and_then(|n| n.as_str())
                .map(|n| n.eq_ignore_ascii_case(want))
                .unwrap_or(false)
        }) {
            let name = a
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or(want)
                .to_string();
            let url = a
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .ok_or_else(|| format!("Download-URL für {} fehlt", name))?;
            return Ok((name, url.to_string()));
        }
    }
    let hint = names.join(", ");
    let fallback = assets.iter().find_map(|a| {
        let name = a.get("name").and_then(|n| n.as_str())?;
        if !name.starts_with("whisper-bin") || !name.ends_with(".zip") {
            return None;
        }
        if cfg!(target_os = "windows") && !name.to_ascii_lowercase().contains("win") {
            return None;
        }
        if cfg!(target_os = "macos") && !name.to_ascii_lowercase().contains("mac") && !name.contains("universal") {
            return None;
        }
        let url = a.get("browser_download_url").and_then(|u| u.as_str())?;
        Some((name.to_string(), url.to_string()))
    });
    fallback.ok_or_else(|| {
        format!(
            "Kein passendes whisper.cpp-Binary für diese Plattform gefunden (versucht: {}).",
            hint
        )
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct WhisperReleaseInfo {
    tag: String,
    assets: Vec<serde_json::Value>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) async fn fetch_latest_whisper_release() -> Result<WhisperReleaseInfo, String> {
    let api_url = "https://api.github.com/repos/ggml-org/whisper.cpp/releases/latest";
    let client = reqwest::Client::builder()
        .user_agent("Quassel/1.0")
        .build()
        .map_err(|e| e.to_string())?;
    let release: serde_json::Value = client
        .get(api_url)
        .send()
        .await
        .map_err(|e| format!("Release-Infos laden fehlgeschlagen: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Release-JSON parsen fehlgeschlagen: {}", e))?;
    let tag = release
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("unknown")
        .to_string();
    let assets = release
        .get("assets")
        .and_then(|a| a.as_array())
        .cloned()
        .ok_or("Keine Release-Assets gefunden")?;
    Ok(WhisperReleaseInfo { tag, assets })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn prune_whisper_binaries_keep_models(root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    let keep_names: HashSet<String> = [WHISPER_MANIFEST_FILE, "models"]
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let mut entries: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(root).map_err(|e| e.to_string())?.flatten() {
        entries.push(e.path());
    }
    for p in entries {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if keep_names.contains(&name) {
            continue;
        }
        if p.is_dir() {
            tokio::fs::remove_dir_all(&p)
                .await
                .map_err(|e| format!("Ordner entfernen fehlgeschlagen ({}): {}", p.display(), e))?;
        } else if p.is_file() {
            tokio::fs::remove_file(&p)
                .await
                .map_err(|e| format!("Datei entfernen fehlgeschlagen ({}): {}", p.display(), e))?;
        }
    }
    Ok(())
}

/// Verwalteter Installationsordner hat Vorrang; sonst gültiger konfigurierter Pfad.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn emit_progress(sink: &dyn ProgressSink, stage: &str, loaded: u64, total: Option<u64>) {
    crate::progress::emit_progress(sink, stage, loaded, total);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn download_and_install_whisper(
    sink: Arc<dyn ProgressSink>,
    install_path: String,
) -> Result<String, String> {
    let base = Path::new(install_path.trim());
    if base.exists() && !base.is_dir() {
        return Err("Pfad ist keine Verzeichnis".into());
    }
    if !base.exists() {
        std::fs::create_dir_all(base).map_err(|e| format!("Ordner anlegen fehlgeschlagen: {}", e))?;
    }

    emit_progress(sink.as_ref(), "release", 0, None);

    let release = fetch_latest_whisper_release().await?;
    let (asset_name, download_url) = pick_whisper_release_asset(&release.assets)?;
    let tag = release.tag.as_str();

    log::info!("Lade whisper.cpp {} ({}) herunter...", tag, asset_name);

    let client = reqwest::Client::builder()
        .user_agent("Quassel/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Download fehlgeschlagen: {}", e))?;

    let total = response.content_length();
    emit_progress(sink.as_ref(), "download", 0, total);

    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    let mut loaded: u64 = 0;
    let mut last_emit = 0u64;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download lesen fehlgeschlagen: {}", e))?;
        loaded += chunk.len() as u64;
        bytes.extend_from_slice(&chunk);
        if loaded - last_emit > 256 * 1024 || loaded == 0 {
            last_emit = loaded;
            emit_progress(sink.as_ref(), "download", loaded, total);
        }
    }
    emit_progress(sink.as_ref(), "download", loaded, Some(loaded));

    emit_progress(sink.as_ref(), "extract", 0, None);
    let temp_zip = std::env::temp_dir().join(format!("quassel_whisper_{}.zip", std::process::id()));
    tokio::fs::write(&temp_zip, &bytes)
        .await
        .map_err(|e| format!("Zip temporär speichern fehlgeschlagen: {}", e))?;

    let file = std::fs::File::open(&temp_zip)
        .map_err(|e| format!("Zip öffnen fehlgeschlagen: {}", e))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Zip lesen fehlgeschlagen: {}", e))?;

    archive
        .extract(base)
        .map_err(|e| format!("Entpacken fehlgeschlagen: {}", e))?;

    let _ = std::fs::remove_file(&temp_zip);

    if find_whisper_exe_dir(base, 0).is_none() {
        return Err(
            "Whisper-Binary nach dem Entpacken nicht gefunden – bitte erneut versuchen oder Plattform melden."
                .into(),
        );
    }

    write_whisper_manifest(base, tag, &asset_name)?;

    log::info!("whisper.cpp {} installiert in {}", tag, base.display());
    Ok(base.to_string_lossy().to_string())
}

pub async fn download_whisper_model(
    sink: Arc<dyn ProgressSink>,
    whisper_path: String,
    model_filename: String,
) -> Result<String, String> {
    let base = Path::new(whisper_path.trim());
    if !base.exists() || !base.is_dir() {
        return Err("Whisper-Ordner existiert nicht oder ist kein Verzeichnis".into());
    }

    let filename = Path::new(model_filename.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim();
    if filename.is_empty() || !ALLOWED_MODEL_FILES.contains(&filename) {
        return Err(format!(
            "Ungültiges Modell. Erlaubt: {}",
            ALLOWED_MODEL_FILES[..5].join(", ")
        ));
    }

    let download_url = format!(
        "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}",
        filename
    );

    let client = reqwest::Client::builder()
        .user_agent("Quassel/1.0")
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;

    log::info!("Lade Modell {} herunter...", filename);

    let response = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Download fehlgeschlagen: {}", e))?;

    let total = response.content_length();
    emit_progress(sink.as_ref(), "download", 0, total);

    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    let mut loaded: u64 = 0;
    let mut last_emit = 0u64;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download lesen fehlgeschlagen: {}", e))?;
        loaded += chunk.len() as u64;
        bytes.extend_from_slice(&chunk);
        if loaded - last_emit > 512 * 1024 || loaded == 0 {
            last_emit = loaded;
            emit_progress(sink.as_ref(), "download", loaded, total);
        }
    }
    emit_progress(sink.as_ref(), "download", loaded, Some(loaded));

    emit_progress(sink.as_ref(), "save", 0, None);
    // Speichern in models/ Unterordner (detect_whisper sucht dort)
    let models_dir = base.join("models");
    if !models_dir.exists() {
        std::fs::create_dir_all(&models_dir).map_err(|e| e.to_string())?;
    }
    let dest = models_dir.join(filename);

    tokio::fs::write(&dest, &bytes)
        .await
        .map_err(|e| format!("Modell speichern fehlgeschlagen: {}", e))?;

    let result_str = dest.to_string_lossy().to_string();
    log::info!("Modell installiert: {}", result_str);
    Ok(result_str)
}

fn validate_model_filename(model_filename: &str) -> Result<&'static str, String> {
    let filename = Path::new(model_filename.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim();
    if filename.is_empty() || !ALLOWED_MODEL_FILES.contains(&filename) {
        return Err(format!(
            "Ungültiges Modell. Erlaubt: {}",
            ALLOWED_MODEL_FILES[..5].join(", ")
        ));
    }
    Ok(ALLOWED_MODEL_FILES
        .iter()
        .copied()
        .find(|f| *f == filename)
        .unwrap())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn remove_all_models(base: &Path) -> Result<(), String> {
    for name in collect_whisper_models(&[base.to_path_buf()]) {
        for dir in [base.to_path_buf(), base.join("models")] {
            let p = dir.join(&name);
            if p.is_file() {
                tokio::fs::remove_file(&p).await.map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}


async fn transcribe_audio_local_inner(
    wav_path: String,
    whisper_path: String,
    model_name: Option<String>,
    language: Option<String>,
) -> Result<String, String> {
    let base = Path::new(whisper_path.trim());
    if !base.exists() || !base.is_dir() {
        return Err("Whisper-Ordner nicht gefunden".into());
    }

    let exe_dir = find_whisper_exe_dir(base, 0).unwrap_or_else(|| base.to_path_buf());
    let mut exec_path: Option<PathBuf> = None;
    for name in whisper_exec_names() {
        let p = exe_dir.join(name);
        if p.exists() && p.is_file() {
            exec_path = Some(p);
            break;
        }
    }
    let work_dir = exec_path.as_ref().and_then(|p| p.parent().map(PathBuf::from));
    let exec: std::ffi::OsString = exec_path
        .map(|p| p.into_os_string())
        .or_else(|| find_whisper_in_path().map(|s| std::ffi::OsString::from(s)))
        .ok_or("whisper/main weder im Ordner noch im System-PATH. Bitte whisper.cpp herunterladen oder in PATH legen.")?;

    const MODEL_PREFERENCE: &[&str] =
        &["large-v3", "large-v2", "large", "medium", "small", "base", "tiny"];
    let mut candidates: Vec<PathBuf> = Vec::new();
    let model_dirs = [
        exe_dir.clone(),
        base.to_path_buf(),
        exe_dir.join("models"),
        base.join("models"),
        base.join("whisper-large-v3"),
        base.join("whisper-large-v2"),
    ];
    for dir in &model_dirs {
        if dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_file()
                        && path.extension().map(|x| x == "bin").unwrap_or(false)
                    {
                        candidates.push(path);
                    }
                }
            }
        }
    }
    if candidates.is_empty() && base.is_dir() {
        if let Ok(entries) = std::fs::read_dir(base) {
            for e in entries.flatten() {
                let sub = e.path();
                if sub.is_dir() {
                    if let Ok(sub_entries) = std::fs::read_dir(&sub) {
                        for se in sub_entries.flatten() {
                            let path = se.path();
                            if path.is_file()
                                && path.extension().map(|x| x == "bin").unwrap_or(false)
                            {
                                candidates.push(path);
                            }
                        }
                    }
                }
            }
        }
    }
    let model = match model_name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => candidates
            .into_iter()
            .find(|p| {
                p.file_stem()
                    .map(|s| s.to_string_lossy().contains(name))
                    .unwrap_or(false)
            }),
        _ => MODEL_PREFERENCE.iter().find_map(|pref| {
            candidates
                .iter()
                .find(|p| {
                    p.file_stem()
                        .map(|s| s.to_string_lossy().contains(pref))
                        .unwrap_or(false)
                })
                .cloned()
        }),
    };
    let model = model.ok_or("Kein ggml-Modell gefunden. Bitte ggml-*.bin herunterladen.")?;

    let wav_in = Path::new(wav_path.trim());
    let wav_canon = wav_in
        .canonicalize()
        .unwrap_or_else(|_| wav_in.to_path_buf());
    let wav_path_str = wav_canon.to_string_lossy().to_string();

    let wav_bytes = tokio::fs::metadata(&wav_canon)
        .await
        .map(|m| m.len())
        .ok();
    let lang_log = language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    log::info!(
        "Whisper: exe={} | modell={} | wav={} | bytes={:?} | sprache={:?} | gewähltes_modell_arg={:?}",
        exec.to_string_lossy(),
        model.display(),
        wav_path_str,
        wav_bytes,
        lang_log,
        model_name.as_deref().map(str::trim)
    );

    let run_dir = work_dir.as_ref().map(|p| p.as_path()).unwrap_or(&exe_dir);

    let mut cmd = std::process::Command::new(&exec);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    if run_dir.is_dir() {
        cmd.current_dir(run_dir);
    }
    cmd.arg("-m").arg(&model);
    cmd.arg("-f").arg(&wav_path_str);
    cmd.arg("-otxt");
    if let Some(lang) = &language {
        if !lang.is_empty() {
            cmd.arg("-l").arg(lang);
        }
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Whisper-Ausführung fehlgeschlagen: {}", e))?;

    let stderr_preview = String::from_utf8_lossy(&output.stderr);
    let stdout_preview = String::from_utf8_lossy(&output.stdout);
    let mut candidates = whisper_txt_candidate_paths(&wav_canon, Some(run_dir));
    if let Some(p) = whisper_txt_path_from_stderr(&stderr_preview) {
        candidates.push(p);
    }
    candidates = unique_path_vec(candidates);
    let any_txt = candidates.iter().any(|p| p.exists());
    let kandidaten_log = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    log::info!(
        "Whisper: exit_ok={} exit_code={:?} | txt_kandidat_existiert={} | kandidaten=[{}] | stdout_bytes={} stderr_bytes={}",
        output.status.success(),
        output.status.code(),
        any_txt,
        truncate_for_log(&kandidaten_log, 500),
        output.stdout.len(),
        output.stderr.len()
    );

    // Bei Exit-Code != 0: Prüfen ob trotzdem eine Ausgabedatei existiert
    // (main.exe liefert ggf. Exit 1 wegen Deprecation-Warnung, hat aber transkribiert)
    if !output.status.success() {
        if let Some((text, _)) = read_whisper_transcript_from_candidates(&candidates).await {
            if !text.is_empty() {
                log::info!("Whisper lieferte trotz Exit != 0 gültige Ausgabe (z. B. Deprecation-Warnung)");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let exit = output.status.code().unwrap_or(-1);
        let err_msg = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|s| s.trim().to_string())
            .or_else(|| {
                stdout.lines().find(|l| !l.trim().is_empty()).map(|s| s.trim().to_string())
            })
            .unwrap_or_else(|| {
                if !stderr.is_empty() {
                    stderr.trim().to_string()
                } else if !stdout.is_empty() {
                    stdout.trim().to_string()
                } else {
                    format!("Exit-Code {} (keine Meldung – prüfe Modell, Pfad und ffmpeg)", exit)
                }
            });
        log::error!("Whisper exit={} stderr: {}", exit, stderr);
        log::error!("Whisper stdout: {}", stdout);
        return Err(format!("Whisper Fehler ({}): {}", exit, err_msg));
    }

    let from_file = read_whisper_transcript_from_candidates(&candidates).await;
    let mut text = from_file.as_ref().map(|(t, _)| t.clone()).unwrap_or_default();
    if text.is_empty() {
        text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    }

    let quelle = if from_file.is_some() {
        "wav.txt"
    } else if !text.is_empty() {
        "stdout"
    } else {
        "leer"
    };
    let gelesen_von = from_file
        .as_ref()
        .map(|(_, p)| p.display().to_string())
        .unwrap_or_else(|| "-".into());

    log::info!(
        "Whisper: rohtext_zeichen={} quelle={} gelesen_von={}",
        text.chars().count(),
        quelle,
        gelesen_von
    );

    if text.is_empty() {
        log::warn!(
            "Whisper: leeres Transkript | wav_bytes={:?} | kandidaten=[{}] | stderr={} | stdout={}",
            wav_bytes,
            truncate_for_log(&kandidaten_log, 1500),
            truncate_for_log(&stderr_preview, 3000),
            truncate_for_log(&stdout_preview, 3000)
        );
        return Err("Whisper lieferte leeren Text. Prüfe Audioqualität und Modell.".into());
    }

    {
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
        "status" | "resolve" => {
            let resolved = resolve_whisper_path(data_root, &configured)?;
            let status = detect_whisper(resolved.clone())?;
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
            let manifest = read_whisper_manifest(&root);
            Ok(serde_json::json!({
                "installed": installed,
                "path": resolved,
                "model": model,
                "status": status,
                "installedRelease": manifest.as_ref().map(|m| &m.release_tag),
                "installedAsset": manifest.as_ref().map(|m| &m.asset_name),
            }))
        }
        "check_update" => {
            let exec_found = detect_whisper(path_str.clone())?
                .get("execFound")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !exec_found {
                return Ok(serde_json::json!({
                    "updateAvailable": false,
                    "installed": false,
                    "path": path_str,
                    "reason": "not_installed"
                }));
            }
            let manifest = read_whisper_manifest(&root);
            let latest = fetch_latest_whisper_release().await?;
            let installed_tag = manifest.map(|m| m.release_tag);
            let update_available = installed_tag
                .as_deref()
                .map(|t| t != latest.tag.as_str())
                .unwrap_or(true);
            Ok(serde_json::json!({
                "updateAvailable": update_available,
                "installedRelease": installed_tag,
                "latestRelease": latest.tag,
                "path": path_str
            }))
        }
        "update_binaries" => {
            let exec_found = detect_whisper(path_str.clone())?
                .get("execFound")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !exec_found {
                download_and_install_whisper(sink.clone(), path_str.clone()).await?;
            } else {
                prune_whisper_binaries_keep_models(&root).await?;
                download_and_install_whisper(sink, path_str.clone()).await?;
            }
            let status = detect_whisper(path_str.clone())?;
            Ok(serde_json::json!({
                "installed": status.get("found").and_then(|v| v.as_bool()).unwrap_or(false),
                "path": path_str,
                "status": status,
                "installedRelease": read_whisper_manifest(&root).map(|m| m.release_tag),
            }))
        }
        "uninstall" => {
            if root.exists() {
                tokio::fs::remove_dir_all(&root)
                    .await
                    .map_err(|e| format!("Deinstallation fehlgeschlagen: {}", e))?;
            }
            Ok(serde_json::json!({
                "found": false,
                "installed": false,
                "path": path_str
            }))
        }
        "install" | "change_model" => {
            let raw = model_filename.as_deref().unwrap_or("ggml-base.bin");
            let with_bin = if raw.ends_with(".bin") {
                raw.to_string()
            } else {
                format!("{}.bin", raw)
            };
            let model = validate_model_filename(&with_bin)?;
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
