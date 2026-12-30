# Quassel (monorepo)

**Hauptbranch:** [`main`](https://github.com/FullHouseDevelopment/quassel) (Full House). Spiegel: [`beverton/quassel`](https://github.com/beverton/quassel). Modulare Architektur mit **local-transcribe**; Legacy **0.2.x** unter [`legacy/quassel-0.2/`](legacy/quassel-0.2/).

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

**Windows-Installer (Download):** [Full House Releases](https://github.com/FullHouseDevelopment/quassel/releases/latest) (NSIS `Quassel_*_x64-setup.exe`).

Build lokal (NSIS via `scripts\build-release.bat` oder):

```bash
npm run tauri:build -w quassel-desktop -- --bundles nsis
```

Ergebnis: `target\release\bundle\nsis\Quassel_<version>_x64-setup.exe` (z. B. `Quassel_0.3.6_x64-setup.exe`)

## Anderen Tauri-Apps einbinden

1. Rust: `tauri-plugin-local-transcribe` + `.plugin(tauri_plugin_local_transcribe::init())`
2. npm: `"local-transcribe": "…"` und `LocalTranscribe.connect()`
3. Capabilities: `local-transcribe:default`

Siehe [`examples/minimal-tauri-host/README.md`](examples/minimal-tauri-host/README.md).

## Lizenz

**[Quassel License](LICENSE)** — kostenlos nutzbar, wir speichern keine Daten.

- **Erlaubt:** private, berufliche und sonstige Nutzung, auch im kommerziellen Kontext.
- **Nicht erlaubt:** Quassel selbst verkaufen, weiterverkaufen oder als bezahltes Produkt bzw. bezahlten Hosting-Dienst anbieten.

Die Lizenzen von **Drittanbieter-Engines** (z. B. whisper.cpp, Sherpa-ONNX) im Katalog bleiben unverändert und gelten zusätzlich.