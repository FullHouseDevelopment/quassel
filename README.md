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
- **Rust** **1.94.0** via rustup (`rust-toolchain.toml` — `quassel-dev.bat` installiert das Toolchain)
- **Windows C++:** [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) mit Workload **„Desktopentwicklung mit C++“** (MSVC + Windows SDK). Ohne `link.exe` baut Rust/Tauri nicht — VS Code allein reicht nicht.
- **ffmpeg** wird bei lokaler Engine automatisch unter `%LOCALAPPDATA%\\…\\local-transcribe\\ffmpeg` installiert (Internet beim ersten Setup)

## Entwicklung

**Windows (ein Klick):** Doppelklick auf [`quassel-dev.bat`](quassel-dev.bat) — führt `npm install` und `npm run tauri:dev` aus.

Bei Firmen-TLS: `.npmrc.tls.example` nach `.npmrc.tls` kopieren (wird von der Bat gelesen, ist in `.gitignore`).

```bash
npm ci
npm run tauri:dev
```

Build-Installer (Windows NSIS):

```bash
npm run tauri:build

Frischen Windows-Installer: `scripts\build-release.bat` (braucht **NSIS**, wird per `ensure-nsis.bat` ggf. per winget installiert). Installer: `target\release\bundle\nsis\Quassel_0.3.0_x64-setup.exe` (**nicht** `legacy\…\0.1.0`).
# apps/quassel-desktop/src-tauri/target/release/bundle/nsis/*.exe
```

## Anderen Tauri-Apps einbinden

1. Rust: `tauri-plugin-local-transcribe` + `.plugin(tauri_plugin_local_transcribe::init())`
2. npm: `"local-transcribe": "…"` und `LocalTranscribe.connect()`
3. Capabilities: `local-transcribe:default`

Siehe [`examples/minimal-tauri-host/README.md`](examples/minimal-tauri-host/README.md).

## Lizenz

**[PolyForm Noncommercial 1.0.0](LICENSE)** — Quassel ist ein gemeinschaftliches Projekt **ohne Monetarisierungsziel**.

- **Erlaubt:** private Nutzung, Bildung, Forschung, gemeinnützige Organisationen (kostenlos nutzen, ändern, teilen unter gleichen Bedingungen).
- **Nicht erlaubt:** kommerzielle Nutzung (Verkauf, kostenpflichtiger SaaS, Einbau in kostenpflichtige Produkte) ohne separate Vereinbarung.

Die Lizenzen von **Drittanbieter-Engines** (z. B. whisper.cpp, Sherpa-ONNX) im Katalog bleiben unverändert und gelten zusätzlich.