//! Ab v0.3.3 liegen Engines unter `{app_local}/local-transcribe/`.
//! Bis v0.3.2: `{app_local}/whisper` — hier zusammenführen oder Legacy-Ordner entfernen.

use crate::engines::whisper_impl::{detect_whisper, managed_whisper_root};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MARKER: &str = ".legacy-whisper-migrated-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyWhisperMigration {
    pub merged_from_legacy: bool,
    pub removed_legacy_dir: bool,
}

fn marker_path(data_root: &Path) -> PathBuf {
    data_root.join(MARKER)
}

fn legacy_whisper_root(data_root: &Path) -> Option<PathBuf> {
    let parent = data_root.parent()?;
    Some(parent.join("whisper"))
}

fn whisper_install_usable(path: &Path) -> Result<bool, String> {
    if !path.is_dir() {
        return Ok(false);
    }
    let status = detect_whisper(path.to_string_lossy().into_owned())?;
    let exec = status
        .get("execFound")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let found = status
        .get("found")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let has_models = status
        .get("models")
        .and_then(|v| v.as_array())
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    Ok(found || (exec && has_models))
}

fn copy_file_if_missing(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(src, dest).map_err(|e| e.to_string())?;
    Ok(())
}

fn merge_tree_into(src: &Path, dest: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let file_name = entry.file_name();
        let to = dest.join(file_name);
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_dir() {
            merge_tree_into(&from, &to)?;
        } else if file_type.is_file() {
            copy_file_if_missing(&from, &to)?;
        }
    }
    Ok(())
}

fn remove_dir_best_effort(path: &Path) {
    if path.exists() {
        let _ = fs::remove_dir_all(path);
    }
}

fn dir_is_empty_or_gone(path: &Path) -> bool {
    !path.exists()
        || fs::read_dir(path)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false)
}

/// Einmalig: Inhalt von `../whisper` nach `local-transcribe/whisper` übernehmen, Legacy löschen.
pub fn migrate_legacy_whisper_layout(data_root: &Path) -> Result<LegacyWhisperMigration, String> {
    let mut out = LegacyWhisperMigration {
        merged_from_legacy: false,
        removed_legacy_dir: false,
    };

    if marker_path(data_root).exists() {
        return Ok(out);
    }

    let Some(legacy) = legacy_whisper_root(data_root) else {
        finish_migration(data_root)?;
        return Ok(out);
    };

    if !legacy.exists() {
        finish_migration(data_root)?;
        return Ok(out);
    }

    fs::create_dir_all(data_root).map_err(|e| e.to_string())?;

    let managed = managed_whisper_root(data_root);
    let legacy_ok = whisper_install_usable(&legacy)?;
    let managed_ok = whisper_install_usable(&managed)?;

    if legacy_ok {
        if !managed.exists() {
            match fs::rename(&legacy, &managed) {
                Ok(()) => {
                    out.merged_from_legacy = true;
                    out.removed_legacy_dir = true;
                    finish_migration(data_root)?;
                    return Ok(out);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    merge_tree_into(&legacy, &managed)?;
                    out.merged_from_legacy = true;
                }
                Err(e) => return Err(format!("Whisper-Migration (verschieben): {}", e)),
            }
        } else {
            merge_tree_into(&legacy, &managed)?;
            out.merged_from_legacy = true;
        }
    }

  // Nach Merge oder wenn nur noch Reste im Legacy-Ordner: aufräumen wenn sicher.
    let managed_ok_after = whisper_install_usable(&managed).unwrap_or(managed_ok);
    if dir_is_empty_or_gone(&legacy) {
        remove_dir_best_effort(&legacy);
        out.removed_legacy_dir = !legacy.exists();
    } else if managed_ok_after && legacy_ok {
        remove_dir_best_effort(&legacy);
        out.removed_legacy_dir = !legacy.exists();
    } else if !legacy_ok {
        remove_dir_best_effort(&legacy);
        out.removed_legacy_dir = !legacy.exists();
    }

    if !legacy.exists() {
        finish_migration(data_root)?;
    } else if !whisper_install_usable(&legacy).unwrap_or(false) {
        remove_dir_best_effort(&legacy);
        if !legacy.exists() {
            out.removed_legacy_dir = true;
            finish_migration(data_root)?;
        }
    } else if managed_ok_after && out.merged_from_legacy {
        log::warn!(
            "Legacy-Whisper-Ordner konnte nicht vollständig entfernt werden: {}",
            legacy.display()
        );
    } else if managed_ok_after {
        finish_migration(data_root)?;
    }

    Ok(out)
}

fn finish_migration(data_root: &Path) -> Result<(), String> {
    write_marker(data_root)
}

fn write_marker(data_root: &Path) -> Result<(), String> {
    fs::create_dir_all(data_root).map_err(|e| e.to_string())?;
    fs::write(marker_path(data_root), "ok").map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn marker_skips_second_run() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("local-transcribe");
        fs::create_dir_all(&data).unwrap();
        write_marker(&data).unwrap();

        let r = migrate_legacy_whisper_layout(&data).unwrap();
        assert!(!r.merged_from_legacy);
    }

    #[test]
    fn merges_legacy_into_existing_managed_without_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path();
        let legacy = app.join("whisper");
        let data = app.join("local-transcribe");
        let managed = managed_whisper_root(&data);
        fs::create_dir_all(legacy.join("models")).unwrap();
        fs::create_dir_all(managed.join("models")).unwrap();
        fs::write(legacy.join("models").join("ggml-tiny.bin"), b"legacy").unwrap();
        fs::write(managed.join("models").join("ggml-base.bin"), b"managed").unwrap();
        fs::write(managed.join("whisper.exe"), b"").unwrap();
        fs::write(legacy.join("main.exe"), b"old-runtime").unwrap();

        let r = migrate_legacy_whisper_layout(&data).unwrap();
        assert!(r.merged_from_legacy);
        assert_eq!(
            fs::read(managed.join("models").join("ggml-base.bin")).unwrap(),
            b"managed"
        );
        let tiny = fs::read(managed.join("models").join("ggml-tiny.bin")).unwrap();
        assert_eq!(tiny, b"legacy");
        assert!(!legacy.exists());
    }

    #[test]
    fn renames_legacy_whisper_when_managed_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path();
        let legacy = app.join("whisper");
        let data = app.join("local-transcribe");
        fs::create_dir_all(&legacy).unwrap();
        fs::create_dir_all(legacy.join("models")).unwrap();
        fs::write(legacy.join("models").join("ggml-base.bin"), b"x").unwrap();
        fs::write(legacy.join("whisper.exe"), b"").unwrap();

        let r = migrate_legacy_whisper_layout(&data).unwrap();
        assert!(r.merged_from_legacy);
        assert!(r.removed_legacy_dir);
        assert!(managed_whisper_root(&data).join("models").join("ggml-base.bin").is_file());
        assert!(!legacy.exists());
    }
}