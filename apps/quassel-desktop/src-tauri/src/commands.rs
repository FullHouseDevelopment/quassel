//! Tauri-Befehle des Quassel-Hosts (Injection, Aufnahme, Remote-API-Transkription).
//! Lokale Engines: `tauri-plugin-local-transcribe` + `local-transcribe-core`.
use crate::output_server::{LastResult, LastResultState};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::inject;

fn local_transcribe_data_root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())
        .map(|d| d.join("local-transcribe"))
}

fn needs_conversion(path: &str) -> bool {
    local_transcribe_core::audio::needs_transcription_prep(path)
}

/// Beendet den Prozess sofort (ohne auf die Webview zu warten).
#[tauri::command]
pub fn quit_app() {
    crate::tray::force_quit();
}

/// Löscht eine Aufnahme-Datei nur unter Temp oder App-Daten (Schutz vor beliebigem Pfad).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn remove_recording_file_if_safe(app: AppHandle, path: String) -> Result<(), String> {
    let p = PathBuf::from(path.trim());
    if !p.is_absolute() {
        return Err("Pfad nicht absolut".into());
    }
    let path_canon = p.canonicalize().map_err(|e| e.to_string())?;

    let temp = std::env::temp_dir().canonicalize().map_err(|e| e.to_string())?;
    let in_temp = path_canon.starts_with(&temp);

    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let data = data.canonicalize().map_err(|e| e.to_string())?;
    let in_data = path_canon.starts_with(&data);

    let local = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let local = local.canonicalize().map_err(|e| e.to_string())?;
    let in_local = path_canon.starts_with(&local);

    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let cache = cache.canonicalize().map_err(|e| e.to_string())?;
    let in_cache = path_canon.starts_with(&cache);

    if !(in_temp || in_data || in_local || in_cache) {
        return Err("Löschen nur für temporäre Aufnahmen erlaubt".into());
    }
    tokio::fs::remove_file(&path_canon)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn remove_recording_file_if_safe(_app: AppHandle, _path: String) -> Result<(), String> {
    Ok(())
}

/// Ziel-Fenster beim Aufnahmestart merken (für späteres Einfügen).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn capture_inject_target(app: AppHandle) -> Result<(), String> {
    inject::capture(&app)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn capture_inject_target(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

/// Text einfügen: gespeichertes Ziel fokussieren + Paste (Clipboard setzt das Frontend).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn inject_text(_text: String) -> Result<(), String> {
    inject::paste()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn inject_text(_text: String) -> Result<(), String> {
    Err("Text-Injection nur auf Desktop unterstützt".into())
}

/// Audio per ffmpeg zu WAV konvertieren (16 kHz mono).
#[tauri::command]
pub async fn convert_audio_to_wav(app: AppHandle, source_path: String) -> Result<String, String> {
    let root = local_transcribe_data_root(&app)?;
    local_transcribe_core::audio::convert_audio_to_wav(&root, source_path).await
}

/// Transkribiert Audio über die Remote-HTTP-API (nicht lokale Engine).
#[tauri::command]
pub async fn transcribe_audio(
    app: AppHandle,
    audio_path: String,
    api_base: String,
    language: Option<String>,
    callback_url: Option<String>,
    last_result: State<'_, LastResultState>,
) -> Result<String, String> {
    let converted = needs_conversion(&audio_path);
    let wav_path = if converted {
        convert_audio_to_wav(app.clone(), audio_path.clone()).await?
    } else {
        audio_path.clone()
    };

    let result = transcribe_audio_core(
        wav_path.clone(),
        api_base,
        language,
        callback_url,
        last_result,
    )
    .await;

    if converted {
        let _ = tokio::fs::remove_file(Path::new(&wav_path)).await;
    }

    result
}

async fn transcribe_audio_core(
    wav_path: String,
    api_base: String,
    language: Option<String>,
    callback_url: Option<String>,
    last_result: State<'_, LastResultState>,
) -> Result<String, String> {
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

    {
        let mut state = last_result.write().await;
        *state = Some(LastResult {
            text: text.clone(),
            source: "recording".into(),
            status: "ok".into(),
        });
    }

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

/// ffmpeg installiert (App-Ordner oder PATH).
#[tauri::command]
pub fn check_ffmpeg(app: AppHandle) -> bool {
    let Ok(root) = local_transcribe_data_root(&app) else {
        return false;
    };
    local_transcribe_core::ffmpeg_runtime::ffmpeg_status(&root)
        .get("installed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}