/**
 * Quassel - Speech-to-Text mit Tauri
 */
import './style.css'
import { t, type Locale } from './i18n'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { writeText } from '@tauri-apps/plugin-clipboard-manager'
import { register, unregister } from '@tauri-apps/plugin-global-shortcut'
import { startRecording, stopRecording } from 'tauri-plugin-mic-recorder-api'
import { Store } from '@tauri-apps/plugin-store'

let store: Store

interface Config {
  api_base: string
  output_api_port: number
  callback_url: string
  hotkey: string
  language: string
  recording_mode: string
  transcription_mode: string
  whisper_path: string
  whisper_model: string
  direct_insert: boolean
  theme: string
  locale: string
}

const defaults: Config = {
  api_base: 'http://127.0.0.1:8000',
  output_api_port: 9876,
  callback_url: '',
  hotkey: 'Alt+1',
  language: '',
  recording_mode: 'toggle',
  transcription_mode: 'api',
  whisper_path: '',
  whisper_model: '',
  direct_insert: false,
  theme: '',
  locale: 'de'
}

async function loadConfig(): Promise<Config> {
  const keys = Object.keys(defaults) as (keyof Config)[]
  const cfg: Partial<Config> = {}
  for (const k of keys) {
    const v = await store.get(k)
    cfg[k] = (v ?? defaults[k]) as never
  }
  return { ...defaults, ...cfg }
}

async function saveConfig(cfg: Partial<Config>) {
  if (!store) return
  for (const [k, v] of Object.entries(cfg)) {
    await store.set(k, v)
  }
  await store.save()
}

let config: Config = { ...defaults }

function getLocale(): Locale {
  return (config.locale === 'en' ? 'en' : 'de') as Locale
}

function applyLocale(locale: Locale) {
  document.documentElement.lang = locale === 'en' ? 'en' : 'de'
  document.querySelectorAll<HTMLElement>('[data-i18n]').forEach((el) => {
    const key = el.getAttribute('data-i18n')
    if (key) el.textContent = t(locale, key)
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-placeholder]').forEach((el) => {
    const key = el.getAttribute('data-i18n-placeholder')
    if (key && el instanceof HTMLInputElement) el.placeholder = t(locale, key)
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-opt]').forEach((el) => {
    const key = el.getAttribute('data-i18n-opt')
    if (key) el.textContent = t(locale, key)
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-title]').forEach((el) => {
    const key = el.getAttribute('data-i18n-title')
    if (key) el.setAttribute('title', t(locale, key))
  })
  const settingsClose = document.getElementById('settings-close')
  if (settingsClose) settingsClose.setAttribute('title', t(locale, 'close'))
  if (statusEl.textContent === 'Bereit' || statusEl.textContent === 'Ready') {
    statusEl.textContent = t(locale, 'ready')
  }
  if (resultEl.classList.contains('empty') && (resultEl.textContent === '(Leer)' || resultEl.textContent === '(Empty)')) {
    resultEl.textContent = t(locale, 'resultEmpty')
  }
}
let isRecording = false
let currentHotkey: string | null = null
let continuousIntervalId: ReturnType<typeof setInterval> | null = null
let continuousSegmentBusy = false
const CONTINUOUS_SEGMENT_SECONDS = 8

const statusEl = document.getElementById('status')!
const resultEl = document.getElementById('result')!
const recordBtn = document.getElementById('record-btn')!
const fileBtn = document.getElementById('file-btn')!
const injectBtn = document.getElementById('inject-btn') as HTMLButtonElement
const settingsBtn = document.getElementById('settings-btn')!
const settingsPanel = document.getElementById('settings-panel')!
const settingsCloseBtn = document.getElementById('settings-close')!
const apiBaseInput = document.getElementById('api-base') as HTMLInputElement
const callbackInput = document.getElementById('callback-url') as HTMLInputElement
const languageInput = document.getElementById('language') as HTMLSelectElement
const hotkeyInput = document.getElementById('hotkey') as HTMLInputElement
const recordingModeSelect = document.getElementById('recording-mode') as HTMLSelectElement
const directInsertCheckbox = document.getElementById('direct-insert') as HTMLInputElement
const themeBtn = document.getElementById('theme-btn')!
const themeSelect = document.getElementById('theme-select') as HTMLSelectElement | null
const localeSelect = document.getElementById('locale-select') as HTMLSelectElement | null
const settingsSaveBtn = document.getElementById('settings-save')!
const transcriptionModeSelect = document.getElementById('transcription-mode') as HTMLSelectElement
const apiSettingsPanel = document.getElementById('api-settings')!
const whisperSettingsPanel = document.getElementById('whisper-settings')!
const whisperPathInput = document.getElementById('whisper-path') as HTMLInputElement
const whisperFolderBtn = document.getElementById('whisper-folder-btn')!
const whisperStatusEl = document.getElementById('whisper-status')!
const whisperModelSelect = document.getElementById('whisper-model') as HTMLSelectElement
const whisperFullInstallBtn = document.getElementById('whisper-full-install-btn') as HTMLButtonElement
const whisperInstallBtn = document.getElementById('whisper-install-btn') as HTMLButtonElement
const whisperModelsInstallBtn = document.getElementById('whisper-models-install-btn') as HTMLButtonElement
const whisperModelDownloadSelect = document.getElementById('whisper-model-download') as HTMLSelectElement
const whisperDownloadProgressEl = document.getElementById('whisper-download-progress')!
const whisperProgressFillEl = document.getElementById('whisper-progress-fill') as HTMLElement
const whisperProgressTextEl = document.getElementById('whisper-progress-text')!

function setStatus(msg: string, isError = false) {
  statusEl.textContent = msg
  statusEl.className = isError ? 'status error' : 'status'
}

function setResult(text: string) {
  resultEl.textContent = text || t(getLocale(), 'resultEmpty')
  resultEl.classList.toggle('empty', !text)
  injectBtn.disabled = !text
}

async function doTranscribe(wavPath: string, append = false): Promise<string> {
  setStatus('Transkribiere...')
  try {
    let text: string
    if (config.transcription_mode === 'local') {
      text = await invoke<string>('transcribe_audio_local', {
        audioPath: wavPath,
        whisperPath: config.whisper_path,
        modelName: config.whisper_model || undefined,
        language: config.language || undefined
      })
    } else {
      text = await invoke<string>('transcribe_audio', {
        audioPath: wavPath,
        apiBase: config.api_base,
        language: config.language || undefined,
        callbackUrl: config.callback_url || undefined
      })
    }
    const existing = resultEl.textContent && resultEl.textContent !== '(Leer)' ? resultEl.textContent : ''
    const combined = append && existing ? `${existing} ${text}`.trim() : text
    setResult(combined)
    setStatus(append ? 'Segment fertig' : 'Fertig')
    if (config.direct_insert && text) {
      try {
        await writeText(text)
        await invoke('inject_text', { text })
        setStatus(append ? 'Segment eingefügt' : 'Eingefügt')
      } catch (e) {
        setStatus(`Einfügen fehlgeschlagen: ${e}`, true)
      }
    }
    return text
  } catch (e) {
    const msg = String(e)
    setStatus(msg, true)
    throw e
  }
}

async function handleStartRecording() {
  if (isRecording) return
  try {
    await startRecording()
    isRecording = true
    recordBtn.classList.add('recording')
    recordBtn.textContent = t(getLocale(), 'stop')
    const mode = config.recording_mode || 'toggle'
    if (mode === 'continuous') {
      setResult('')
      setStatus('Continuous: Aufnahme läuft...')
      continuousIntervalId = setInterval(async () => {
        if (!isRecording || continuousSegmentBusy) return
        continuousSegmentBusy = true
        try {
          const path = await stopRecording()
          if (path) await doTranscribe(path, true)
          if (!isRecording) return
          await startRecording()
          setStatus('Continuous: Aufnahme läuft...')
        } catch (e) {
          if (continuousIntervalId) clearInterval(continuousIntervalId)
          continuousIntervalId = null
          isRecording = false
          recordBtn.classList.remove('recording')
          recordBtn.textContent = t(getLocale(), 'record')
          setStatus(String(e), true)
        } finally {
          continuousSegmentBusy = false
        }
      }, CONTINUOUS_SEGMENT_SECONDS * 1000)
    } else {
      setStatus('Aufnahme läuft...')
    }
  } catch (e) {
    setStatus(String(e), true)
  }
}

async function handleStopRecording() {
  if (!isRecording) return
  isRecording = false
  if (continuousIntervalId) {
    clearInterval(continuousIntervalId)
    continuousIntervalId = null
  }
  setStatus('Stoppe...')
  try {
    const path = await stopRecording()
    if (path) {
      const mode = config.recording_mode || 'toggle'
      await doTranscribe(path, mode === 'continuous')
    } else {
      setStatus('Keine Aufnahme', true)
    }
  } catch (e) {
    if (config.recording_mode === 'continuous' && String(e).includes('No recording')) {
      setStatus('Fertig')
    } else {
      setStatus(String(e), true)
    }
  }
  recordBtn.classList.remove('recording')
  recordBtn.textContent = t(getLocale(), 'record')
}

recordBtn.addEventListener('click', async () => {
  if (isRecording) {
    await handleStopRecording()
  } else {
    await handleStartRecording()
  }
})

fileBtn.addEventListener('click', async () => {
  const selected = await open({
    multiple: false,
    directory: false,
    filters: [
      { name: 'Audio', extensions: ['wav', 'mp3', 'm4a', 'ogg', 'opus', 'webm', 'flac'] }
    ]
  })
  if (selected && typeof selected === 'string') {
    await doTranscribe(selected)
  }
})

function updateTranscriptionModeUI() {
  const mode = transcriptionModeSelect.value
  if (mode === 'api') {
    apiSettingsPanel.classList.remove('hidden')
    whisperSettingsPanel.classList.add('hidden')
  } else {
    apiSettingsPanel.classList.add('hidden')
    whisperSettingsPanel.classList.remove('hidden')
    checkWhisperPath()
  }
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} MB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function showDownloadProgress(percent: number | null, loaded?: number, total?: number, stage?: string) {
  whisperDownloadProgressEl.classList.remove('hidden')
  const stageLabels: Record<string, string> = {
    release: 'Release-Infos laden...',
    download: total != null && total > 0
      ? `${formatBytes(loaded ?? 0)} / ${formatBytes(total)}`
      : loaded != null
        ? `${formatBytes(loaded)} geladen...`
        : 'Download läuft...',
    extract: 'Entpacken...',
    save: 'Speichern...'
  }
  whisperProgressTextEl.textContent = stageLabels[stage ?? 'download'] ?? stage ?? 'Download...'
  whisperProgressFillEl.style.width = percent != null ? `${Math.min(100, percent)}%` : '30%'
}

function hideDownloadProgress() {
  whisperDownloadProgressEl.classList.add('hidden')
  whisperProgressFillEl.style.width = '0%'
  whisperProgressTextEl.textContent = ''
}

const DEFAULT_MODEL = 'ggml-base.bin'

function updateWhisperInstallButton(installed: boolean) {
  if (installed) {
    whisperInstallBtn.textContent = '✓ Bereits installiert'
    whisperInstallBtn.classList.add('installed')
    whisperFullInstallBtn.classList.add('installed')
    whisperFullInstallBtn.textContent = '✓ Bereits installiert'
  } else {
    whisperInstallBtn.textContent = 'whisper.cpp herunterladen & installieren'
    whisperInstallBtn.classList.remove('installed')
    whisperFullInstallBtn.textContent = 'Vollständige Installation (whisper.cpp + Modell)'
    whisperFullInstallBtn.classList.remove('installed')
  }
}

async function checkWhisperPath() {
  const path = whisperPathInput.value.trim()
  if (!path) {
    whisperStatusEl.textContent = 'Ordner auswählen'
    whisperStatusEl.className = 'whisper-status'
    whisperStatusEl.title = ''
    updateWhisperInstallButton(false)
    return
  }
  try {
    const result = await invoke<{ found: boolean; execPath?: string; models?: string[]; error?: string }>('detect_whisper', { whisperPath: path })
    if (result.found) {
      whisperStatusEl.textContent = `✓ Gefunden: ${result.models?.length ?? 0} Modell(e)`
      whisperStatusEl.className = 'whisper-status ok'
      whisperStatusEl.title = path
      updateWhisperInstallButton(true)
      const modelSel = whisperModelSelect
      const savedModel = config.whisper_model
      modelSel.innerHTML = '<option value="">Automatisch (beste Qualität)</option>'
      for (const m of result.models ?? []) {
        const opt = document.createElement('option')
        opt.value = m.replace(/\.bin$/, '')
        opt.textContent = m
        modelSel.appendChild(opt)
      }
      if (savedModel && Array.from(modelSel.options).some((o) => o.value === savedModel)) {
        modelSel.value = savedModel
      } else {
        modelSel.value = ''
      }
    } else {
      whisperStatusEl.textContent = `✗ ${result.error ?? 'Nicht gefunden'}`
      whisperStatusEl.className = 'whisper-status err'
      whisperStatusEl.title = ''
      updateWhisperInstallButton(false)
    }
  } catch {
    whisperStatusEl.textContent = '✗ Prüfung fehlgeschlagen'
    whisperStatusEl.className = 'whisper-status err'
    whisperStatusEl.title = ''
    updateWhisperInstallButton(false)
  }
}

transcriptionModeSelect.addEventListener('change', updateTranscriptionModeUI)

whisperFolderBtn.addEventListener('click', async () => {
  const selected = await open({
    multiple: false,
    directory: true
  })
  if (selected && typeof selected === 'string') {
    whisperPathInput.value = selected
    checkWhisperPath()
    await applyAndSaveSettings()
  }
})

whisperFullInstallBtn.addEventListener('click', async () => {
  const selected = await open({
    multiple: false,
    directory: true,
    title: 'Installationsordner wählen (whisper.cpp + Modell werden hier installiert)'
  })
  if (!selected || typeof selected !== 'string') return
  whisperFullInstallBtn.disabled = true
  whisperInstallBtn.disabled = true
  whisperModelsInstallBtn.disabled = true
  whisperStatusEl.textContent = 'Installation läuft...'
  whisperStatusEl.className = 'whisper-status'
  showDownloadProgress(null)
  try {
    const installPath = await invoke<string>('download_and_install_whisper', {
      installPath: selected
    })
    whisperPathInput.value = installPath
    whisperStatusEl.textContent = 'whisper.cpp installiert, lade Modell...'
    const modelPath = await invoke<string>('download_whisper_model', {
      whisperPath: installPath,
      modelFilename: DEFAULT_MODEL
    })
    whisperStatusEl.textContent = `✓ Vollständig installiert: ${modelPath}`
    whisperStatusEl.className = 'whisper-status ok'
    whisperStatusEl.title = modelPath
    await checkWhisperPath()
    await applyAndSaveSettings()
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
    updateWhisperInstallButton(false)
  } finally {
    hideDownloadProgress()
    whisperFullInstallBtn.disabled = false
    whisperInstallBtn.disabled = false
    whisperModelsInstallBtn.disabled = false
  }
})

whisperInstallBtn.addEventListener('click', async () => {
  const selected = await open({
    multiple: false,
    directory: true,
    title: 'Installationsordner für whisper.cpp wählen'
  })
  if (!selected || typeof selected !== 'string') return
  whisperInstallBtn.disabled = true
  whisperInstallBtn.textContent = 'Lade herunter...'
  whisperStatusEl.textContent = 'Download läuft...'
  whisperStatusEl.className = 'whisper-status'
  showDownloadProgress(null)
  try {
    const installPath = await invoke<string>('download_and_install_whisper', {
      installPath: selected
    })
    whisperPathInput.value = installPath
    whisperStatusEl.textContent = '✓ Installiert'
    whisperStatusEl.className = 'whisper-status ok'
    await checkWhisperPath()
    await applyAndSaveSettings()
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
    updateWhisperInstallButton(false)
  } finally {
    hideDownloadProgress()
    whisperInstallBtn.disabled = false
  }
})

whisperModelsInstallBtn.addEventListener('click', async () => {
  let whisperPath = whisperPathInput.value.trim()
  if (!whisperPath) {
    const selected = await open({
      multiple: false,
      directory: true,
      title: 'Whisper-Ordner wählen (Modell wird in Unterordner "models" gespeichert)'
    })
    if (!selected || typeof selected !== 'string') return
    whisperPath = selected
    whisperPathInput.value = whisperPath
    await applyAndSaveSettings()
  }
  const modelFile = whisperModelDownloadSelect.value
  whisperModelsInstallBtn.disabled = true
  whisperModelsInstallBtn.textContent = 'Lade...'
  whisperStatusEl.textContent = `Lade ${modelFile}...`
  whisperStatusEl.className = 'whisper-status'
  showDownloadProgress(null)
  try {
    const savedPath = await invoke<string>('download_whisper_model', {
      whisperPath,
      modelFilename: modelFile
    })
    whisperStatusEl.textContent = `✓ Modell installiert: ${savedPath}`
    whisperStatusEl.className = 'whisper-status ok'
    whisperStatusEl.title = savedPath
    await checkWhisperPath()
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
  } finally {
    hideDownloadProgress()
    whisperModelsInstallBtn.disabled = false
    whisperModelsInstallBtn.textContent = 'Modell herunterladen'
  }
})

whisperPathInput.addEventListener('input', () => {
  if (transcriptionModeSelect.value === 'local') checkWhisperPath()
})
whisperPathInput.addEventListener('blur', () => {
  if (transcriptionModeSelect.value === 'local') checkWhisperPath()
})

injectBtn.addEventListener('click', async () => {
  const text = resultEl.textContent
  if (!text || text === '(Leer)') return
  try {
    await writeText(text)
    await invoke('inject_text', { text })
    setStatus('Text eingefügt')
  } catch (e) {
    setStatus(String(e), true)
  }
})

themeBtn.addEventListener('click', cycleTheme)

settingsBtn.addEventListener('click', () => {
  settingsPanel.classList.toggle('hidden')
})

settingsCloseBtn.addEventListener('click', () => {
  settingsPanel.classList.add('hidden')
  applyAndSaveSettings().catch((e) => console.warn('Settings save:', e))
})

function applyTheme(theme: string) {
  const html = document.documentElement
  if (theme === 'light' || theme === 'dark') {
    html.dataset.theme = theme
  } else {
    delete html.dataset.theme
  }
  const isDark = theme === 'dark' || (theme === '' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  themeBtn.textContent = isDark ? '☀️' : '🌙'
  themeBtn.title = isDark ? 'Zu Hell wechseln' : 'Zu Dunkel wechseln'
}

function cycleTheme() {
  const isDark = config.theme === 'dark' || (config.theme === '' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  const next = isDark ? 'light' : 'dark'
  config.theme = next
  if (themeSelect) themeSelect.value = next
  applyTheme(next)
  saveConfig(config)
}

async function applyAndSaveSettings() {
  const theme = themeSelect?.value?.trim() ?? config.theme
  const locale = (localeSelect?.value ?? config.locale) as Locale
  config = {
    ...config,
    api_base: apiBaseInput.value.trim() || defaults.api_base,
    callback_url: callbackInput.value.trim(),
    language: languageInput.value.trim(),
    hotkey: hotkeyInput.value.trim() || defaults.hotkey,
    transcription_mode: transcriptionModeSelect.value,
    recording_mode: recordingModeSelect.value,
    whisper_path: whisperPathInput.value.trim(),
    whisper_model: whisperModelSelect.value.trim(),
    direct_insert: directInsertCheckbox.checked,
    theme,
    locale: locale === 'en' ? 'en' : 'de'
  }
  applyTheme(config.theme)
  applyLocale(getLocale())
  await saveConfig(config)

  if (currentHotkey) {
    await unregister(currentHotkey)
  }
  currentHotkey = config.hotkey
  if (currentHotkey) {
    try {
      const mode = config.recording_mode || 'toggle'
      await register(currentHotkey, (event) => {
        if (mode === 'push_to_talk') {
          if (event.state === 'Pressed') {
            handleStartRecording()
          } else if (event.state === 'Released') {
            handleStopRecording()
          }
        } else {
          if (event.state === 'Pressed') {
            recordBtn.click()
          }
        }
      })
      setStatus(`Hotkey: ${currentHotkey}`)
    } catch (e) {
      setStatus(`Hotkey-Fehler: ${e}`, true)
    }
  }
}

settingsSaveBtn.addEventListener('click', async () => {
  await applyAndSaveSettings()
  settingsPanel.classList.add('hidden')
})

/** Erkennt gedrückte Tastenkombination und liefert Tauri-Format (z.B. "Alt+1", "Control+Shift+A") */
function captureHotkey(e: KeyboardEvent): string | null {
  const isMac = /Mac|iPod|iPhone|iPad/.test(navigator.platform)
  const mods: string[] = []
  if (e.ctrlKey) mods.push('Control')
  if (e.altKey) mods.push('Alt')
  if (e.shiftKey) mods.push('Shift')
  if (e.metaKey) mods.push(isMac ? 'CommandOrControl' : 'Meta')

  const code = e.code
  const key = e.key
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(key)) return null // Nur Modifier → warten auf Taste

  let k = ''
  if (code.startsWith('Digit')) k = code.slice(-1)
  else if (code.startsWith('Key')) k = key.length === 1 ? key.toUpperCase() : key
  else if (code.startsWith('F') && /^F[1-9]\d?$/.test(code)) k = code
  else if (key === ' ') k = 'Space'
  else if (['Enter', 'Tab', 'Escape', 'Backspace', 'Delete'].includes(key)) k = key
  else if (key.length === 1) k = key.toUpperCase()
  else return null

  if (!k) return null
  return mods.length ? [...mods, k].join('+') : k
}

function setupHotkeyCapture() {
  hotkeyInput.addEventListener('focus', () => {
    hotkeyInput.dataset.recording = 'true'
    hotkeyInput.placeholder = 'Tastenkombination drücken...'
  })
  hotkeyInput.addEventListener('blur', () => {
    hotkeyInput.dataset.recording = 'false'
    hotkeyInput.placeholder = 'Alt+1'
  })
  hotkeyInput.addEventListener('keydown', (e) => {
    if (hotkeyInput.dataset.recording !== 'true') return
    if (e.key === 'Escape') {
      e.preventDefault()
      hotkeyInput.value = config.hotkey
      hotkeyInput.blur()
      return
    }
    const combo = captureHotkey(e)
    if (combo) {
      e.preventDefault()
      e.stopPropagation()
      hotkeyInput.value = combo
      hotkeyInput.dataset.recording = 'false'
      hotkeyInput.blur()
      applyAndSaveSettings()
    }
  })
}

setupHotkeyCapture()

// Auto-Save: Einstellungen bei jeder Änderung speichern
for (const el of [apiBaseInput, callbackInput, hotkeyInput, whisperPathInput]) {
  el.addEventListener('change', () => applyAndSaveSettings())
  el.addEventListener('blur', () => applyAndSaveSettings())
}
for (const el of [languageInput, transcriptionModeSelect, recordingModeSelect, whisperModelSelect, directInsertCheckbox]) {
  el.addEventListener('change', () => applyAndSaveSettings())
}
if (themeSelect) themeSelect.addEventListener('change', () => applyAndSaveSettings())
if (localeSelect) localeSelect.addEventListener('change', () => applyAndSaveSettings())

async function init() {
  listen<{ stage: string; loaded?: number; total?: number; percent?: number }>(
    'whisper-download-progress',
    (ev) => {
      const { stage, loaded = 0, total, percent } = ev.payload
      showDownloadProgress(percent ?? null, loaded, total, stage)
    }
  ).catch(() => {})
  try {
    store = await Store.load('quassel-config.json')
    config = await loadConfig()
  } catch (e) {
    console.warn('Store nicht geladen:', e)
    config = { ...defaults }
  }
  apiBaseInput.value = config.api_base
  callbackInput.value = config.callback_url
  languageInput.value = config.language
  hotkeyInput.value = config.hotkey
  directInsertCheckbox.checked = config.direct_insert
  transcriptionModeSelect.value = config.transcription_mode
  recordingModeSelect.value = config.recording_mode || 'toggle'
  whisperPathInput.value = config.whisper_path
  whisperModelSelect.value = config.whisper_model
  if (themeSelect) themeSelect.value = config.theme || ''
  if (localeSelect) localeSelect.value = config.locale || 'de'
  applyTheme(config.theme || '')
  applyLocale(getLocale())
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    if (!config.theme) applyTheme('')
  })
  updateTranscriptionModeUI()

  if (config.hotkey) {
    currentHotkey = config.hotkey
    try {
      const mode = config.recording_mode || 'toggle'
      await register(config.hotkey, (event) => {
        if (mode === 'push_to_talk') {
          if (event.state === 'Pressed') handleStartRecording()
          else if (event.state === 'Released') handleStopRecording()
        } else {
          if (event.state === 'Pressed') recordBtn.click()
        }
      })
      setStatus(`Bereit (Hotkey: ${config.hotkey})`)
    } catch (e) {
      console.warn('Hotkey:', e)
      setStatus('Bereit (Hotkey nicht registriert)')
    }
  } else {
    setStatus('Bereit')
  }
  setResult('')
}

document.addEventListener('DOMContentLoaded', () => {
  setTimeout(init, 200)
})
