//! Einheitliche Updater-Konfiguration:
//! - Mit `updater.pub`: pubkey per TAURI_CONFIG in die eingebettete Config mergen.
//! - Ohne `updater.pub`: Updater-Plugin aus der effektiven Config entfernen (Dev/CI ohne Signierung).

fn main() {
  println!("cargo:rustc-check-cfg=cfg(has_updater_pubkey)");
  println!("cargo:rerun-if-changed=updater.pub");
  println!("cargo:rerun-if-changed=tauri.conf.json");
  println!("cargo:rerun-if-changed=icons/icon.ico");
  println!("cargo:rerun-if-changed=icons/128x128.png");

  let pub_path = std::path::Path::new("updater.pub");
  if pub_path.exists() {
    println!("cargo:rustc-cfg=has_updater_pubkey");
    let pubkey = std::fs::read_to_string(pub_path).expect("updater.pub lesen");
    let patch = serde_json::json!({
      "plugins": {
        "updater": {
          "pubkey": pubkey.trim(),
          "endpoints": [
            "https://github.com/FullHouseDevelopment/quassel/releases/latest/download/latest.json"
          ],
          "windows": {
            "installMode": "passive"
          }
        }
      },
      "bundle": {
        // Ein Installer (embed WebView2) — kein separates Updater-NSIS mit Online-WebView2-Download.
        "createUpdaterArtifacts": false,
        "windows": {
          "webviewInstallMode": {
            "type": "embedBootstrapper",
            "silent": true
          }
        }
      }
    });
    std::env::set_var("TAURI_CONFIG", patch.to_string());
  } else {
    let patch = serde_json::json!({
      "plugins": {
        "updater": null
      },
      "bundle": {
        "createUpdaterArtifacts": false
      }
    });
    std::env::set_var("TAURI_CONFIG", patch.to_string());
  }

  tauri_build::build();
}