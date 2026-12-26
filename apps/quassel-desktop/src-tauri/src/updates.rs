//! App- und Whisper-Update-Prüfung (zentral)
use serde_json::Value;
use tauri::{AppHandle, Manager};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use local_transcribe_core::runtime_updates;
use local_transcribe_core::LocalTranscribeService;

const GITHUB_REPO: &str = "FullHouseDevelopment/quassel";

#[derive(Debug)]
struct GitHubRelease {
    tag: String,
    description: String,
    web_url: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn fetch_latest_github_release() -> Result<GitHubRelease, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);
    let client = reqwest::Client::builder()
        .user_agent("Quassel-Updater")
        .build()
        .map_err(|e| e.to_string())?;
    let body: Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("GitHub-Release-Abfrage fehlgeschlagen: {}", e))?
        .json()
        .await
        .map_err(|e| format!("GitHub-Antwort ungültig: {}", e))?;
    let tag = body
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    if tag.is_empty() {
        return Err("Release ohne tag_name".into());
    }
    let description = body
        .get("body")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    let web_url = body
        .get("html_url")
        .and_then(|t| t.as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("https://github.com/{}/releases/tag/{}", GITHUB_REPO, tag));
    Ok(GitHubRelease {
        tag,
        description,
        web_url,
    })
}

pub fn normalize_version_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('v').to_string()
}

pub fn version_is_newer(candidate: &str, current: &str) -> bool {
    let c = parse_version_parts(candidate);
    let cur = parse_version_parts(current);
    let n = c.len().max(cur.len());
    for i in 0..n {
        let a = *c.get(i).unwrap_or(&0);
        let b = *cur.get(i).unwrap_or(&0);
        if a > b {
            return true;
        }
        if a < b {
            return false;
        }
    }
    false
}

fn parse_version_parts(v: &str) -> Vec<u64> {
    normalize_version_tag(v)
        .split('.')
        .map(|p| {
            p.split('-')
                .next()
                .unwrap_or(p)
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn engines_update_status(app: &AppHandle) -> Result<Value, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("local-transcribe");
    let svc = LocalTranscribeService::new(dir)?;
    let whisper = runtime_updates::check_engine_update("whisper", svc.data_root()).await?;
    let sherpa = runtime_updates::check_engine_update("sherpa", svc.data_root()).await?;
    Ok(serde_json::json!({
        "whisper": whisper,
        "sherpa": sherpa,
    }))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
async fn engines_update_status(_app: &AppHandle) -> Result<Value, String> {
    Ok(serde_json::json!({}))
}

#[tauri::command]
pub async fn check_all_updates(
    app: AppHandle,
    _configured_path: Option<String>,
) -> Result<Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    let engines = engines_update_status(&app).await?;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let app_json = match fetch_latest_github_release().await {
        Ok(rel) => {
            let latest = normalize_version_tag(&rel.tag);
            let cur = normalize_version_tag(current);
            serde_json::json!({
                "currentVersion": current,
                "latestVersion": rel.tag,
                "updateAvailable": version_is_newer(&latest, &cur),
                "releaseUrl": rel.web_url,
                "releaseNotes": rel.description,
                "latestJsonUrl": format!(
                    "https://github.com/{}/releases/latest/download/latest.json",
                    GITHUB_REPO
                ),
            })
        }
        Err(e) => serde_json::json!({
            "currentVersion": current,
            "updateAvailable": false,
            "error": e,
        }),
    };

    #[cfg(any(target_os = "android", target_os = "ios"))]
    let app_json = serde_json::json!({
        "currentVersion": current,
        "updateAvailable": false,
    });

    let whisper = engines.get("whisper").cloned().unwrap_or(Value::Null);
    Ok(serde_json::json!({
        "app": app_json,
        "engines": engines,
        "whisper": whisper,
    }))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), String> {
    let u = url.trim();
    if u.is_empty() {
        return Err("Leere URL".into());
    }
    if !u.starts_with("https://") && !u.starts_with("http://") {
        return Err("Nur http(s)-URLs erlaubt".into());
    }
    open::that(u).map_err(|e| format!("Link öffnen fehlgeschlagen: {}", e))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub async fn open_external_url(_url: String) -> Result<(), String> {
    Err("Nur auf Desktop verfügbar".into())
}