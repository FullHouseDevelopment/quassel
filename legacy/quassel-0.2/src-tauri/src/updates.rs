//! App- und Whisper-Update-Prüfung (zentral)
use serde_json::Value;
use tauri::AppHandle;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::commands::{
    detect_whisper, fetch_latest_whisper_release, managed_whisper_root, read_whisper_manifest,
};

/// GitLab-Projekt für Quassel-Releases
const GITLAB_PROJECT_ENCODED: &str = "com-mit-group1%2Fquassel";

#[derive(Debug)]
struct GitLabRelease {
    tag: String,
    description: String,
    web_url: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn fetch_latest_gitlab_release() -> Result<GitLabRelease, String> {
    let url = format!(
        "https://gitlab.com/api/v4/projects/{}/releases?per_page=1",
        GITLAB_PROJECT_ENCODED
    );
    let client = reqwest::Client::builder()
        .user_agent("Quassel-Updater")
        .build()
        .map_err(|e| e.to_string())?;
    let body: Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("GitLab-Release-Abfrage fehlgeschlagen: {}", e))?
        .json()
        .await
        .map_err(|e| format!("GitLab-Antwort ungültig: {}", e))?;
    let first = body
        .as_array()
        .and_then(|a| a.first())
        .ok_or("Kein Release auf GitLab gefunden")?;
    let tag = first
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    if tag.is_empty() {
        return Err("Release ohne tag_name".into());
    }
    let description = first
        .get("description")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    let web_url = first
        .get("_links")
        .and_then(|l| l.get("self"))
        .and_then(|s| s.as_str())
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "https://gitlab.com/com-mit-group1/quassel/-/releases/{}",
                tag.trim_start_matches('v')
            )
        });
    Ok(GitLabRelease {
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
async fn whisper_update_status(
    app: &AppHandle,
    configured_path: Option<&str>,
) -> Result<Value, String> {
    let root = managed_whisper_root(app)?;
    let path_str = crate::commands::resolve_whisper_path(app, configured_path.unwrap_or(""))?;
    let status = detect_whisper(path_str.clone())?;
    let installed = status
        .get("found")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let exec_found = status
        .get("execFound")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !exec_found {
        return Ok(serde_json::json!({
            "installed": installed,
            "updateAvailable": false,
            "path": path_str,
            "reason": if installed { "unknown" } else { "not_installed" }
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
        "installed": installed,
        "updateAvailable": update_available,
        "installedRelease": installed_tag,
        "latestRelease": latest.tag,
        "path": path_str,
    }))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
async fn whisper_update_status(
    _app: &AppHandle,
    _configured_path: Option<&str>,
) -> Result<Value, String> {
    Ok(serde_json::json!({
        "installed": false,
        "updateAvailable": false,
        "reason": "desktop_only"
    }))
}

#[tauri::command]
pub async fn check_all_updates(
    app: AppHandle,
    configured_path: Option<String>,
) -> Result<Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    let whisper = whisper_update_status(&app, configured_path.as_deref()).await?;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let app_json = match fetch_latest_gitlab_release().await {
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
                    "https://gitlab.com/com-mit-group1/quassel/-/releases/permalink/latest/downloads/latest.json"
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

    Ok(serde_json::json!({
        "app": app_json,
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