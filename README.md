# Quassel (monorepo)

Branch **`feat/local-transcribe-standalone`**: modulare Architektur mit wiederverwendbarem **local-transcribe**. Die Legacy-App **0.2.x** liegt unter [`legacy/quassel-0.2/`](legacy/quassel-0.2/) (entspricht `master`-Layout).

## Struktur

| Pfad | Inhalt |
|------|--------|
| `crates/local-transcribe-core` | Engines, Katalog, Hardware-Empfehlung, Transkription |
| `crates/tauri-plugin-local-transcribe` | Tauri-Invoke + Progress-Events |
| `packages/local-transcribe` | TypeScript-Client (+ optionale UI-Helfer) |
| `apps/quassel-desktop` | Quassel-Host (Inject, Output-API, Mic, Updates) |

## Voraussetzungen

- **Node.js** ≥ 20 (siehe `.nvmrc`)
- **Rust** stable + Plattform-Tools (Windows: Visual Studio Build Tools mit C++)
- **ffmpeg** im PATH (Audio-Konvertierung)

## Entwicklung

```bash
npm ci
npm run tauri:dev
```

Build-Installer (Windows NSIS):

```bash
npm run tauri:build
# apps/quassel-desktop/src-tauri/target/release/bundle/nsis/*.exe
```

## Anderen Tauri-Apps einbinden

1. Rust: `tauri-plugin-local-transcribe` + `.plugin(tauri_plugin_local_transcribe::init())`
2. npm: `"local-transcribe": "…"` und `LocalTranscribe.connect()`
3. Capabilities: `local-transcribe:default`

Siehe [`examples/minimal-tauri-host/README.md`](examples/minimal-tauri-host/README.md).