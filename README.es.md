# Quassel

**Voz-a-Texto** (Speech-to-Text) para Windows, macOS y Linux. Graba audio o transcribe archivos – con atajo de teclado, pegado directo y URL de callback opcional.

---

## Inicio rápido

### 1. Compilar y ejecutar

```bash
npm install
npm run tauri dev
```

### 2. Primeros pasos

1. Abrir **Ajustes** (botón arriba a la derecha)
2. Elegir **Transcripción**:
   - **API remota** – un servidor Whisper API (ej. `http://127.0.0.1:8000`) debe estar en ejecución
   - **Local (whisper.cpp)** – usa whisper.cpp directamente en tu equipo
3. Iniciar **Grabación** o elegir **Transcribir archivo**
4. El texto se muestra y se puede pegar (Ctrl+V) en otras aplicaciones

---

## Transcripción

### API remota

- Introducir URL del servidor (ej. `http://127.0.0.1:8000`)
- Endpoint API: `POST {api_base}/audio/transcribe`
- Esperado: `multipart/form-data` con archivo `file`
- Parámetro opcional: `?language=es`
- Respuesta: `{ "text": "..." }`

### Local (whisper.cpp)

1. Descargar **whisper.cpp** desde [GitHub](https://github.com/ggml-org/whisper.cpp) o mediante **Instalación completa**
2. Especificar **Carpeta Whisper** (con `whisper.exe` y modelos `ggml-*.bin`)
3. Cambiar de modelo opcionalmente (el tooltip ⓘ muestra la comparación: tiny = rápido, large = mejor calidad)

**Idiomas soportados (transcripción):** Auto, Alemán, Inglés, Chino, Español, Hindi, Árabe, Portugués, Ruso, Japonés, Francés, Bengalí, Coreano, Vietnamita, Turco, Indonesio, Tailandés, Italiano, Neerlandés, Polaco.

---

## Modos de grabación

| Modo | Descripción |
|------|-------------|
| **Alternar** | Pulsar = Iniciar, pulsar de nuevo = Detener |
| **Pulsar para hablar** | Mantener = Grabar, soltar = Detener |
| **Continuo** | Cada ~8 s se crea y añade un segmento |

---

## Atajo de teclado

- Clic en el campo del atajo → pulsar combinación de teclas → se detecta automáticamente
- **Escape** cancela
- Ejemplo: `Alt+1`, `Control+Shift+C`

---

## Pegado directo

Cuando está activo, el texto transcrito se copia inmediatamente al portapapeles y se pega (Ctrl+V) en la última posición enfocada.

---

## URL de callback

Opcional: Tras cada transcripción se envía un POST a la URL:

```json
{ "text": "Texto transcrito", "source": "quassel" }
```

---

## Requisitos

- **Node.js** y **Rust** para desarrollo
- **ffmpeg** (para transcripción local con MP3/M4A/OGG etc.)
- **whisper.cpp** (para transcripción local)
- Opcional: **Servidor Whisper API** para API remota

---

## Licencia

Uso gratuito, no guardamos datos. El uso profesional está permitido. No se permite revender Quassel. Véase [LICENSE](LICENSE).
