# Quassel

**Sprache-zu-Text** (Speech-to-Text) für Windows, macOS und Linux. Nimmt Audio auf oder transkribiert Dateien – mit Hotkey, Direkt-Einfügen und optionaler Callback-URL.

---

## Schnellstart

### 1. Bauen & starten

```bash
npm install
npm run tauri dev
```

### 2. Erste Schritte

1. **Einstellungen** öffnen (Button oben rechts)
2. **Transkription** wählen:
   - **Remote-API** – ein Whisper-API-Server (z. B. `http://127.0.0.1:8000`) muss laufen
   - **Lokal (whisper.cpp)** – nutzt whisper.cpp direkt auf deinem Rechner
3. **Aufnahme** starten oder **Datei transkribieren** wählen
4. Text wird angezeigt und kann per **Text einfügen** (Strg+V) in andere Programme eingefügt werden

---

## Transkription

### Remote-API

- Server-URL eintragen (z. B. `http://127.0.0.1:8000`)
- API-Endpunkt: `POST {api_base}/audio/transcribe`
- Erwartet: `multipart/form-data` mit Datei `file`
- Optionale Query: `?language=de`
- Antwort: `{ "text": "..." }`

### Lokal (whisper.cpp)

1. **whisper.cpp** von [GitHub](https://github.com/ggml-org/whisper.cpp) oder per **Vollständige Installation** herunterladen
2. **Whisper-Ordner** angeben (mit `whisper.exe` und `ggml-*.bin` Modellen)
3. Modell optional wechseln (Tooltip ⓘ zeigt Vergleich: tiny = schnell, large = beste Qualität)

**Unterstützte Sprachen (Transkription):** Auto, Deutsch, Englisch, Chinesisch, Spanisch, Hindi, Arabisch, Portugiesisch, Russisch, Japanisch, Französisch, Bengalisch, Koreanisch, Vietnamesisch, Türkisch, Indonesisch, Thai, Italienisch, Niederländisch, Polnisch.

---

## Aufnahme-Modi

| Modus | Beschreibung |
|-------|--------------|
| **Toggle** | Drücken = Start, nochmal = Stop |
| **Push-to-Talk** | Halten = Aufnahme, Loslassen = Stop |
| **Continuous** | Alle ~8 s wird ein Segment erzeugt und angehängt |

---

## Hotkey

- Klick ins Hotkey-Feld → Tastenkombination drücken → wird automatisch erkannt
- **Escape** bricht ab
- Beispiel: `Alt+1`, `Control+Shift+C`

---

## Direkt einfügen

Wenn aktiv, wird der transkribierte Text sofort in die Zwischenablage kopiert und per Strg+V an die zuletzt fokussierte Stelle eingefügt.

---

## Callback-URL

Optional: Nach jeder Transkription wird ein POST an die URL gesendet:

```json
{ "text": "Transkribierter Text", "source": "quassel" }
```

---

## Voraussetzungen

- **Node.js** und **Rust** für die Entwicklung
- **ffmpeg** (bei Lokal-Transkription für MP3/M4A/OGG etc.)
- **whisper.cpp** (bei lokaler Transkription)
- Optional: **Whisper-API-Server** für Remote-API

---

## Lizenz

Kostenlos nutzbar, wir speichern keine Daten. Nutzung auch im Beruf ist erlaubt. Quassel selbst darf nicht weiterverkauft werden. Siehe [LICENSE](LICENSE).
