//! Tauri Commands für Quassel
use crate::output_server::{LastResult, LastResultState};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use tauri::{Emitter, State};
use zip::ZipArchive;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Exe-Namen in Prioritätsreihenfolge (main.exe ist veraltet, whisper-cli bevorzugen)
fn whisper_exec_names() -> Vec<&'static str> {
    if cfg!(target_os = "windows") {
        vec!["whisper.exe", "whisper-cli.exe", "main.exe", "stream.exe"]
    } else {
        vec!["whisper", "whisper-cli", "main", "stream"]
    }
}

/// Prüft ob ein Befehl (whisper/main) im System-PATH verfügbar ist
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn find_whisper_in_path() -> Option<&'static str> {
    for name in &["whisper", "main"] {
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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use enigo::{Direction::Press, Direction::Release, Keyboard, Key, Settings};

const CONVERTIBLE_EXT: [&str; 7] = [".mp3", ".m4a", ".aac", ".ogg", ".opus", ".webm", ".flac"];

fn needs_conversion(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| format!(".{}", s.to_lowercase()))
        .unwrap_or_default();
    CONVERTIBLE_EXT.contains(&ext.as_str())
}

/// Text in Clipboard schreiben und Strg+V simulieren
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn inject_text(text: String) -> Result<(), String> {
    if text.is_empty() {
        return Err("Kein Text zum Einfügen".into());
    }

    // Clipboard wird vom Frontend gesetzt (tauri-plugin-clipboard-manager)
    // Wir simulieren nur Strg+V
    let mut enigo = enigo::Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;

    let _ = enigo.key(Key::Control, Press);
    let _ = enigo.key(Key::Unicode('v'), enigo::Direction::Click);
    let _ = enigo.key(Key::Control, Release);

    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn inject_text(_text: String) -> Result<(), String> {
    Err("Text-Injection nur auf Desktop unterstützt".into())
}

/// Audio per ffmpeg zu WAV konvertieren (16kHz Mono)
#[tauri::command]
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
#[tauri::command]
pub async fn transcribe_audio(
    audio_path: String,
    api_base: String,
    language: Option<String>,
    callback_url: Option<String>,
    last_result: State<'_, LastResultState>,
) -> Result<String, String> {
    let wav_path = if needs_conversion(&audio_path) {
        convert_audio_to_wav(audio_path.clone()).await?
    } else {
        audio_path.clone()
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let mut url = format!("{}/audio/transcribe", api_base.trim_end_matches('/'));
    if let Some(lang) = &language {
        if !lang.is_empty() {
            url.push_str(&format!("?language={}", lang));
        }
    }

    let file_bytes = tokio::fs::read(&wav_path).await.map_err(|e| e.to_string())?;
    let file_part = reqwest::multipart::Part::bytes(file_bytes)
        .file_name("recording.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;

    let form = reqwest::multipart::Form::new().part("file", file_part);

    let resp = client
        .post(&url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| {
            if e.is_connect() {
                "Server nicht erreichbar. Ist der Transkriptions-Server gestartet?".into()
            } else {
                e.to_string()
            }
        })?;

    if resp.status().as_u16() == 202 {
        return Err("Modell wird geladen – bitte kurz warten und erneut versuchen.".into());
    }

    if !resp.status().is_success() {
        let msg: String = resp
            .json()
            .await
            .unwrap_or_else(|_| "Unbekannter Fehler".into());
        return Err(format!("Server-Fehler: {}", msg));
    }

    let data: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let text = data
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if text.is_empty() {
        return Err("Server antwortete mit leerem Text. Prüfe ob Audio-Modell geladen ist.".into());
    }

    // Last Result speichern
    {
        let mut state = last_result.write().await;
        *state = Some(LastResult {
            text: text.clone(),
            source: "recording".into(),
            status: "ok".into(),
        });
    }

    // Callback senden
    if let Some(url) = callback_url {
        let url = url.trim();
        if !url.is_empty() {
            let client = reqwest::Client::new();
            let _ = client
                .post(url)
                .json(&serde_json::json!({
                    "text": text,
                    "source": "quassel"
                }))
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await;
        }
    }

    Ok(text)
}

/// Prüft ob Whisper (whisper.cpp) am angegebenen Pfad gefunden wird.
/// Erwartet: Ordner mit Executable (whisper/main) und ggml-*.bin Modellen.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn detect_whisper(whisper_path: String) -> Result<serde_json::Value, String> {
    let base = Path::new(whisper_path.trim());
    if !base.exists() || !base.is_dir() {
        return Ok(serde_json::json!({
            "found": false,
            "error": "Ordner nicht gefunden oder kein Verzeichnis"
        }));
    }

    let mut exec_path: Option<PathBuf> = None;
    for name in whisper_exec_names() {
        let p = base.join(name);
        if p.exists() && p.is_file() {
            exec_path = Some(p);
            break;
        }
    }

    // Kein Exe im Ordner? Prüfen ob whisper/main im System-PATH ist
    let exec_from_path: Option<String> = if exec_path.is_none() {
        find_whisper_in_path().map(|s| s.to_string())
    } else {
        None
    };

    let mut models: Vec<String> = Vec::new();
    let model_dirs = [
        base.to_path_buf(),
        base.join("models"),
        base.join("whisper-large-v3"),
        base.join("whisper-large-v2"),
    ];
    for dir in &model_dirs {
        if dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_file() {
                        if let Some(ext) = path.extension() {
                            if ext == "bin" {
                                if let Some(name) = path.file_name() {
                                    models.push(name.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Auch direkte Unterordner durchsuchen (z.B. G:\KI Modelle\audio\whisper-large-v3\)
    if models.is_empty() && base.is_dir() {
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
                                if let Some(name) = path.file_name() {
                                    models.push(name.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let found = (exec_path.is_some() || exec_from_path.is_some()) && !models.is_empty();
    let exec_path_str = exec_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| exec_from_path.clone());
    let error_msg = if !found {
        Some(if exec_path.is_none() && exec_from_path.is_none() {
            "whisper.exe/main weder im Ordner noch im System-PATH gefunden"
        } else {
            "Keine ggml-*.bin Modelle gefunden"
        })
    } else {
        None
    };
    Ok(serde_json::json!({
        "found": found,
        "execPath": exec_path_str,
        "models": models,
        "error": error_msg
    }))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn detect_whisper(_whisper_path: String) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({"found": false, "error": "Lokales Whisper nur auf Desktop verfügbar"}))
}

const PROGRESS_EVENT: &str = "whisper-download-progress";

fn emit_progress(window: &tauri::Window, stage: &str, loaded: u64, total: Option<u64>) {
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
}

/// Lädt whisper.cpp von GitHub herunter und installiert es im gewählten Ordner.
/// Nutzt ggml-org/whisper.cpp releases (whisper-bin-x64.zip für Windows).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn download_and_install_whisper(
    window: tauri::Window,
    install_path: String,
) -> Result<String, String> {
    let base = Path::new(install_path.trim());
    if !base.exists() || !base.is_dir() {
        return Err("Installations-Ordner existiert nicht oder ist kein Verzeichnis".into());
    }

    // GitHub API: Letztes Release von ggml-org/whisper.cpp
    let api_url = "https://api.github.com/repos/ggml-org/whisper.cpp/releases/latest";
    let client = reqwest::Client::builder()
        .user_agent("Quassel/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    emit_progress(&window, "release", 0, None);

    let release: serde_json::Value = client
        .get(api_url)
        .send()
        .await
        .map_err(|e| format!("Release-Infos laden fehlgeschlagen: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Release-JSON parsen fehlgeschlagen: {}", e))?;

    let assets = release
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or("Keine Release-Assets gefunden")?;

    // Plattform-spezifische Zip-Auswahl
    let asset_name = if cfg!(target_os = "windows") {
        if cfg!(target_pointer_width = "64") {
            "whisper-bin-x64.zip"
        } else {
            "whisper-bin-Win32.zip"
        }
    } else if cfg!(target_os = "macos") {
        "whisper-bin-universal.zip"
    } else {
        "whisper-bin-x86_64.zip"
    };

    let download_url = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(asset_name))
        .and_then(|a| a.get("browser_download_url").and_then(|u| u.as_str()))
        .ok_or_else(|| format!("Asset '{}' nicht gefunden. Andere Plattform?", asset_name))?;

    let tag = release
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("unknown");

    log::info!("Lade whisper.cpp {} herunter...", tag);

    let response = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Download fehlgeschlagen: {}", e))?;

    let total = response.content_length();
    emit_progress(&window, "download", 0, total);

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
            emit_progress(&window, "download", loaded, total);
        }
    }
    emit_progress(&window, "download", loaded, Some(loaded));

    emit_progress(&window, "extract", 0, None);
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

    // Ordner finden, der whisper.exe / whisper-cli / main enthält
    // Bevorzugt whisper/whisper-cli vor main (main.exe ist veraltet)
    fn find_exe_dir(base: &Path, depth: u32) -> Option<PathBuf> {
        if depth > 3 {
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
                if let Some(found) = find_exe_dir(&p, depth + 1) {
                    return Some(found);
                }
            }
        }
        None
    }

    let result_path = find_exe_dir(base, 0).unwrap_or_else(|| base.to_path_buf());
    let result_str = result_path.to_string_lossy().to_string();

    log::info!("whisper.cpp installiert in: {}", result_str);
    Ok(result_str)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn download_and_install_whisper(
    _window: tauri::Window,
    _install_path: String,
) -> Result<String, String> {
    Err("Whisper-Installation nur auf Desktop verfügbar".into())
}

/// Erlaubte Modell-Dateinamen (HuggingFace ggerganov/whisper.cpp)
const ALLOWED_MODEL_FILES: &[&str] = &[
    "ggml-tiny.bin",
    "ggml-tiny.en.bin",
    "ggml-tiny-q5_1.bin",
    "ggml-tiny-q8_0.bin",
    "ggml-base.bin",
    "ggml-base.en.bin",
    "ggml-base-q5_1.bin",
    "ggml-base-q8_0.bin",
    "ggml-small.bin",
    "ggml-small.en.bin",
    "ggml-small-q5_1.bin",
    "ggml-small-q8_0.bin",
    "ggml-medium.bin",
    "ggml-medium.en.bin",
    "ggml-medium-q5_0.bin",
    "ggml-medium-q8_0.bin",
    "ggml-large-v1.bin",
    "ggml-large-v2.bin",
    "ggml-large-v2-q5_0.bin",
    "ggml-large-v2-q8_0.bin",
    "ggml-large-v3.bin",
    "ggml-large-v3-q5_0.bin",
    "ggml-large-v3-turbo.bin",
    "ggml-large-v3-turbo-q5_0.bin",
    "ggml-large-v3-turbo-q8_0.bin",
];

/// Lädt ein ggml-Modell von HuggingFace und speichert es im Whisper-Ordner.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn download_whisper_model(
    window: tauri::Window,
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
    emit_progress(&window, "download", 0, total);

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
            emit_progress(&window, "download", loaded, total);
        }
    }
    emit_progress(&window, "download", loaded, Some(loaded));

    emit_progress(&window, "save", 0, None);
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

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn download_whisper_model(
    _window: tauri::Window,
    _whisper_path: String,
    _model_filename: String,
) -> Result<String, String> {
    Err("Modell-Download nur auf Desktop verfügbar".into())
}

/// Transkribiert Audio lokal mit whisper.cpp
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn transcribe_audio_local(
    audio_path: String,
    whisper_path: String,
    model_name: Option<String>,
    language: Option<String>,
    last_result: State<'_, LastResultState>,
) -> Result<String, String> {
    let wav_path = if needs_conversion(&audio_path) {
        convert_audio_to_wav(audio_path.clone()).await?
    } else {
        audio_path.clone()
    };

    let base = Path::new(whisper_path.trim());
    if !base.exists() || !base.is_dir() {
        return Err("Whisper-Ordner nicht gefunden".into());
    }

    let mut exec_path: Option<PathBuf> = None;
    for name in whisper_exec_names() {
        let p = base.join(name);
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
        base.to_path_buf(),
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

    let mut cmd = std::process::Command::new(&exec);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    if let Some(ref wd) = work_dir {
        cmd.current_dir(wd);
    }
    cmd.arg("-m").arg(&model);
    cmd.arg("-f").arg(&wav_path);
    cmd.arg("-otxt");
    if let Some(lang) = &language {
        if !lang.is_empty() {
            cmd.arg("-l").arg(lang);
        }
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Whisper-Ausführung fehlgeschlagen: {}", e))?;

    let txt_path = Path::new(&wav_path).with_extension("wav.txt");

    // Bei Exit-Code != 0: Prüfen ob trotzdem eine Ausgabedatei existiert
    // (main.exe liefert ggf. Exit 1 wegen Deprecation-Warnung, hat aber transkribiert)
    if !output.status.success() {
        if let Ok(content) = tokio::fs::read_to_string(&txt_path).await {
            let text = content.trim();
            if !text.is_empty() {
                log::info!("Whisper lieferte trotz Exit != 0 gültige Ausgabe (z. B. Deprecation-Warnung)");
                let text = text.to_string();
                let mut state = last_result.write().await;
                *state = Some(LastResult {
                    text: text.clone(),
                    source: "whisper_local".into(),
                    status: "ok".into(),
                });
                return Ok(text);
            }
        }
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

    let text = if txt_path.exists() {
        tokio::fs::read_to_string(&txt_path)
            .await
            .map_err(|e| e.to_string())?
            .trim()
            .to_string()
    } else {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    if text.is_empty() {
        return Err("Whisper lieferte leeren Text. Prüfe Audioqualität und Modell.".into());
    }

    {
        let mut state = last_result.write().await;
        *state = Some(LastResult {
            text: text.clone(),
            source: "whisper_local".into(),
            status: "ok".into(),
        });
    }

    Ok(text)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn transcribe_audio_local(
    _audio_path: String,
    _whisper_path: String,
    _model_name: Option<String>,
    _language: Option<String>,
    _last_result: State<'_, LastResultState>,
) -> Result<String, String> {
    Err("Lokales Whisper nur auf Desktop verfügbar".into())
}
