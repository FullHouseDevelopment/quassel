# Quassel

**Speech-to-Text** for Windows, macOS and Linux. Records audio or transcribes files – with hotkey, direct paste, and optional callback URL.

---

## Quick Start

### 1. Build & Run

```bash
npm install
npm run tauri dev
```

### 2. Getting Started

1. Open **Settings** (button top right)
2. Choose **Transcription**:
   - **Remote API** – a Whisper API server (e.g. `http://127.0.0.1:8000`) must be running
   - **Local (whisper.cpp)** – uses whisper.cpp directly on your machine
3. Start **Recording** or choose **Transcribe file**
4. Text is displayed and can be pasted (Ctrl+V) into other applications

---

## Transcription

### Remote API

- Enter server URL (e.g. `http://127.0.0.1:8000`)
- API endpoint: `POST {api_base}/audio/transcribe`
- Expects: `multipart/form-data` with file `file`
- Optional query: `?language=de`
- Response: `{ "text": "..." }`

### Local (whisper.cpp)

1. Download **whisper.cpp** from [GitHub](https://github.com/ggml-org/whisper.cpp) or via **Complete installation**
2. Specify **Whisper folder** (with `whisper.exe` and `ggml-*.bin` models)
3. Optionally switch model (tooltip ⓘ shows comparison: tiny = fast, large = best quality)

**Supported languages (transcription):** Auto, German, English, Chinese, Spanish, Hindi, Arabic, Portuguese, Russian, Japanese, French, Bengali, Korean, Vietnamese, Turkish, Indonesian, Thai, Italian, Dutch, Polish.

---

## Recording Modes

| Mode | Description |
|------|-------------|
| **Toggle** | Press = Start, press again = Stop |
| **Push-to-Talk** | Hold = Record, release = Stop |
| **Continuous** | Every ~8 s a segment is created and appended |

---

## Hotkey

- Click in hotkey field → press key combination → automatically detected
- **Escape** cancels
- Example: `Alt+1`, `Control+Shift+C`

---

## Direct Paste

When enabled, the transcribed text is immediately copied to the clipboard and pasted (Ctrl+V) at the last focused position.

---

## Callback URL

Optional: After each transcription, a POST request is sent to the URL:

```json
{ "text": "Transcribed text", "source": "quassel" }
```

---

## Requirements

- **Node.js** and **Rust** for development
- **ffmpeg** (for local transcription with MP3/M4A/OGG etc.)
- **whisper.cpp** (for local transcription)
- Optional: **Whisper API server** for Remote API

---

## License

**[PolyForm Noncommercial 1.0.0](LICENSE)** — community project, not monetized.

- **Allowed:** personal, educational, research, and nonprofit use; modify and share under the same terms.
- **Not allowed:** commercial use (selling the app, paid SaaS, paid bundles) without a separate commercial license.

Third-party engine licenses listed in the transcription catalog (e.g. whisper.cpp, Sherpa-ONNX) still apply in addition.
