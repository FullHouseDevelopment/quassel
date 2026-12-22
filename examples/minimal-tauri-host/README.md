# minimal-tauri-host

Kurzcheckliste zum Einbinden von **local-transcribe** in eine neue Tauri-2-App:

1. Workspace- oder Pfad-Dependency auf `crates/tauri-plugin-local-transcribe` und `crates/local-transcribe-core`.
2. In `lib.rs`: `.plugin(tauri_plugin_local_transcribe::init())`.
3. `capabilities/default.json`: `"local-transcribe:default"` unter `permissions`.
4. Frontend: `import { LocalTranscribe } from 'local-transcribe'`, dann `catalog` → `recommend` → `install` → `transcribe`.

Vollständiges Beispielprojekt kann später als eigenes `apps/minimal-tauri-host` ergänzt werden; die API ist identisch mit Quassel Desktop.