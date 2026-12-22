use crate::engines::{fetch_latest_whisper_release, read_whisper_manifest};
use serde_json::json;
use std::path::Path;

pub async fn check_engine_update(engine_id: &str, data_root: &Path) -> Result<serde_json::Value, String> {
    match engine_id {
        "whisper" => {
            let root = data_root.join("whisper");
            let manifest = read_whisper_manifest(&root);
            let latest = fetch_latest_whisper_release().await?;
            let installed_tag = manifest.map(|m| m.release_tag);
            let update_available = installed_tag
                .as_deref()
                .map(|t| t != latest.tag.as_str())
                .unwrap_or(true);
            Ok(json!({
                "updateAvailable": update_available,
                "installedRelease": installed_tag,
                "latestRelease": latest.tag,
            }))
        }
        "sherpa" => Ok(json!({
            "updateAvailable": false,
            "note": "Sherpa runtime updates folgen mit Release-Manifest"
        })),
        _ => Err(format!("Unbekannte Engine: {}", engine_id)),
    }
}