/**
 * Quassel - Speech-to-Text mit Tauri
 */
import './style.css'
import { t, type Locale } from './i18n'
import {
  checkAllUpdates,
  formatAppUpdateLine,
  formatWhisperUpdateLine,
  installAppUpdate,
  installWhisperBinaries
} from './updates'
import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { listen } from '@tauri-apps/api/event'
import {
  lt,
  migrateLocalConfig,
  manageLocal,
  modelIdFromSelectValue,
  transcribeWithLocal,
  localSelectionFromConfig,
  displayModelName,
  normalizeLocalModelId,
  type LocalSelection
} from './local-engine'
import type { Catalog, Recommendations } from 'local-transcribe'
import {
  applyRecommendedOption,
  applyConfigToModelSelect,
  populateModelSelect,
  renderModelCompareTable,
  renderSystemCheck,
  type SystemCheckLabels
} from 'local-transcribe/ui'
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
  local_engine_id: string
  local_model_id: string
  direct_insert: boolean
  theme: string
  locale: string
  setup_complete: boolean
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
  local_engine_id: 'whisper',
  local_model_id: 'ggml-base.bin',
  direct_insert: false,
  theme: '',
  locale: 'de',
  setup_complete: false
}

async function loadConfig(): Promise<Config> {
  const keys = Object.keys(defaults) as (keyof Config)[]
  const cfg: Partial<Config> = {}
  for (const k of keys) {
    const v = await store.get(k)
    cfg[k] = (v ?? defaults[k]) as never
  }
  const merged = { ...defaults, ...cfg } as Config
  const local = await migrateLocalConfig(merged)
  merged.local_engine_id = local.local_engine_id
  merged.local_model_id = local.local_model_id
  merged.whisper_model = displayModelName(merged.local_engine_id, merged.local_model_id)
  const rawModel = cfg.local_model_id
  if (rawModel && merged.local_model_id !== rawModel) {
    void saveConfig({
      local_model_id: merged.local_model_id,
      whisper_model: merged.whisper_model
    })
  }
  return merged
}

async function saveConfig(cfg: Partial<Config>) {
  if (!store) return
  for (const [k, v] of Object.entries(cfg)) {
    if (v === undefined) continue
    await store.set(k, v)
  }
  await store.save()
}

const MOD_NAMES = new Set(['Alt', 'Control', 'Shift', 'Meta', 'CommandOrControl'])

function parseHotkey(combo: string): { mods: string; key: string } {
  const parts = combo.split('+').filter(Boolean)
  const mods = parts.filter((p) => MOD_NAMES.has(p))
  const key = parts.find((p) => !MOD_NAMES.has(p)) ?? ''
  return { mods: mods.join('+'), key }
}

function formatHotkey(mods: string, key: string): string {
  const parts = [mods.trim(), key.trim()].filter(Boolean)
  return parts.join('+') || defaults.hotkey
}

function applyHotkeyToInputs(combo: string) {
  const { mods, key } = parseHotkey(combo || defaults.hotkey)
  hotkeyModInput.value = mods
  hotkeyKeyInput.value = key
}

function readHotkeyFromInputs(): string {
  const mods = hotkeyModInput.value.trim() || parseHotkey(defaults.hotkey).mods
  const key = hotkeyKeyInput.value.trim() || parseHotkey(config.hotkey || defaults.hotkey).key
  return formatHotkey(mods, key)
}

let config: Config = { ...defaults }
let localSelection: LocalSelection = localSelectionFromConfig(config)

function getLocale(): Locale {
  return (config.locale === 'en' ? 'en' : 'de') as Locale
}

let hotkeyDetectActive = false
let hotkeyDetectSnapshot = ''

function applyHotkeyDetectButtonLabel() {
  const locale = getLocale()
  hotkeyDetectBtn.textContent = hotkeyDetectActive
    ? t(locale, 'hotkeyDetectStop')
    : t(locale, 'hotkeyDetectStart')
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
  updateWhisperButtons()
  applyHotkeyDetectButtonLabel()
}
let isRecording = false
let stopRecordingInFlight = false
let currentHotkey: string | null = null
let continuousIntervalId: ReturnType<typeof setInterval> | null = null
let continuousSegmentBusy = false
const CONTINUOUS_SEGMENT_SECONDS = 8
const STOP_RECORDING_TIMEOUT_MS = 20_000

async function waitForContinuousSegmentIdle(maxMs = 30_000): Promise<void> {
  const deadline = Date.now() + maxMs
  while (continuousSegmentBusy && Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 50))
  }
}

async function stopRecordingSafe(): Promise<string | null> {
  const path = await Promise.race([
    stopRecording(),
    new Promise<never>((_, reject) =>
      setTimeout(() => reject(new Error('Stoppen hat zu lange gedauert (Mikrofon-Plugin)')), STOP_RECORDING_TIMEOUT_MS)
    )
  ])
  return path || null
}

function resetRecordButton(): void {
  recordBtn.classList.remove('recording')
  recordBtn.textContent = t(getLocale(), 'record')
}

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
const hotkeyModInput = document.getElementById('hotkey-mod') as HTMLInputElement
const hotkeyKeyInput = document.getElementById('hotkey-key') as HTMLInputElement
const hotkeyBlockEl = document.getElementById('hotkey-block')!
const hotkeyDetectBtn = document.getElementById('hotkey-detect-btn') as HTMLButtonElement
const hotkeyDetectHintEl = document.getElementById('hotkey-detect-hint')!
const recordingModeSelect = document.getElementById('recording-mode') as HTMLSelectElement
const directInsertCheckbox = document.getElementById('direct-insert') as HTMLInputElement
const themeBtn = document.getElementById('theme-btn')!
const themeSelect = document.getElementById('theme-select') as HTMLSelectElement | null
const localeSelect = document.getElementById('locale-select') as HTMLSelectElement | null
const settingsSaveBtn = document.getElementById('settings-save')!
const transcriptionModeSelect = document.getElementById('transcription-mode') as HTMLSelectElement
const apiSettingsPanel = document.getElementById('api-settings')!
const whisperSettingsPanel = document.getElementById('whisper-settings')!
const whisperStatusEl = document.getElementById('whisper-status')!
const whisperInstallModelSelect = document.getElementById('whisper-install-model') as HTMLSelectElement
const whisperInstallBtn = document.getElementById('whisper-install-btn') as HTMLButtonElement
const whisperUninstallBtn = document.getElementById('whisper-uninstall-btn') as HTMLButtonElement
const whisperDownloadProgressEl = document.getElementById('whisper-download-progress')!
const whisperProgressFillEl = document.getElementById('whisper-progress-fill') as HTMLElement
const whisperProgressTextEl = document.getElementById('whisper-progress-text')!
const appUpdateLineEl = document.getElementById('app-update-line')!
const whisperUpdateLineEl = document.getElementById('whisper-update-line')!
const checkUpdatesBtn = document.getElementById('check-updates-btn') as HTMLButtonElement
const installAppUpdateBtn = document.getElementById('install-app-update-btn') as HTMLButtonElement
const installWhisperUpdateBtn = document.getElementById('install-whisper-update-btn') as HTMLButtonElement
const setupOverlay = document.getElementById('setup-overlay')!
const setupTranscriptionMode = document.getElementById('setup-transcription-mode') as HTMLSelectElement
const setupWhisperBlock = document.getElementById('setup-whisper-block')!
const setupApiBlock = document.getElementById('setup-api-block')!
const setupWhisperModel = document.getElementById('setup-whisper-model') as HTMLSelectElement
const setupStatusEl = document.getElementById('setup-status')!
const setupContinueBtn = document.getElementById('setup-continue-btn') as HTMLButtonElement
const setupApiBaseInput = document.getElementById('setup-api-base') as HTMLInputElement
const setupDownloadProgressEl = document.getElementById('setup-download-progress')!
const setupProgressFillEl = document.getElementById('setup-progress-fill') as HTMLElement
const setupProgressTextEl = document.getElementById('setup-progress-text')!
const setupSystemCheckEl = document.getElementById('setup-system-check')!
const settingsSystemCheckEl = document.getElementById('settings-system-check')!
const modelCompareTbody = document.getElementById('model-compare-tbody') as HTMLTableSectionElement | null

let catalogData: Catalog | null = null
let recommendData: Recommendations | null = null

function systemCheckLabels(): SystemCheckLabels {
  const locale = getLocale()
  return {
    title: t(locale, 'systemCheckTitle'),
    ram: t(locale, 'systemCheckRam'),
    cpu: t(locale, 'systemCheckCpu'),
    os: t(locale, 'systemCheckOs'),
    ffmpegOk: t(locale, 'systemCheckFfmpegOk'),
    ffmpegMissing: t(locale, 'systemCheckFfmpegMissing'),
    ffmpegUnknown: t(locale, 'systemCheckFfmpegUnknown'),
    recommended: t(locale, 'systemCheckRecommended'),
    hintLowRam: t(locale, 'systemCheckLowRam')
  }
}

async function refreshSystemCheck(target: HTMLElement) {
  try {
    const profile = await lt.hardwareProfile()
    const rec = recommendData ?? (await lt.recommend())
    recommendData = rec
    let ffmpegOk: boolean | null = null
    try {
      const ff = await lt.ffmpegStatus()
      ffmpegOk = !!ff.installed
    } catch {
      ffmpegOk = null
    }
    const label =
      rec.primary.display_name ||
      `${rec.primary.engine_id} / ${rec.primary.model_id}`
    renderSystemCheck(target, profile, rec.primary, label, ffmpegOk, systemCheckLabels())
  } catch (e) {
    target.textContent = String(e)
  }
}

async function loadCatalogUi() {
  catalogData = await lt.catalog()
  recommendData = await lt.recommend()
  populateModelSelect(setupWhisperModel, catalogData)
  populateModelSelect(whisperInstallModelSelect, catalogData)
  applyRecommendedOption(setupWhisperModel, recommendData.primary)
  if (modelCompareTbody) {
    renderModelCompareTable(modelCompareTbody, catalogData)
  }
  applyConfigToModelSelect(
    whisperInstallModelSelect,
    config.local_engine_id || 'whisper',
    config.local_model_id || 'ggml-base.bin'
  )
  applyConfigToModelSelect(
    setupWhisperModel,
    config.local_engine_id || 'whisper',
    config.local_model_id || 'ggml-base.bin'
  )
}

function setStatus(msg: string, isError = false) {
  statusEl.textContent = msg
  statusEl.className = isError ? 'status error' : 'status'
}

function setResult(text: string) {
  resultEl.textContent = text || t(getLocale(), 'resultEmpty')
  resultEl.classList.toggle('empty', !text)
  injectBtn.disabled = !text
}

function resultHasTranscript(): boolean {
  const empty = t(getLocale(), 'resultEmpty')
  const cur = (resultEl.textContent ?? '').trim()
  return cur.length > 0 && cur !== empty && cur !== '(Leer)' && cur !== '(Empty)'
}

async function ensureWhisperReady(): Promise<boolean> {
  if (config.transcription_mode !== 'local') return true
  await syncWhisperPath()
  if (whisperInstalled) return true
  setStatus(t(getLocale(), 'whisperNotInstalled'), true)
  settingsPanel.classList.remove('hidden')
  updateTranscriptionModeUI()
  return false
}

function syncLocalSelectionFromConfig() {
  localSelection = localSelectionFromConfig(config)
}

async function syncWhisperPath(): Promise<void> {
  try {
    syncLocalSelectionFromConfig()
    const result = await manageLocal('resolve', localSelection)
    whisperInstalled = !!(result.installed as boolean | undefined)
    if (typeof result.path === 'string') {
      config.whisper_path = result.path
      localSelection.whisper_path = result.path
    }
    if (typeof result.model === 'string') {
      config.local_model_id = normalizeLocalModelId(
        config.local_engine_id || 'whisper',
        result.model
      )
      config.whisper_model = displayModelName(config.local_engine_id, config.local_model_id)
      localSelection.local_model_id = config.local_model_id
    }
    if (whisperInstalled) {
      await saveConfig({
        whisper_path: config.whisper_path,
        whisper_model: config.whisper_model,
        local_engine_id: config.local_engine_id,
        local_model_id: config.local_model_id
      })
    }
  } catch (e) {
    console.warn('Whisper-Pfad:', e)
  }
}

function applyUpdatesUi(snapshot: Awaited<ReturnType<typeof checkAllUpdates>>) {
  const locale = getLocale()
  const appLine = formatAppUpdateLine(locale, snapshot.app)
  const whisperLine = formatWhisperUpdateLine(locale, snapshot.whisper)
  appUpdateLineEl.textContent = appLine
  whisperUpdateLineEl.textContent = whisperLine
  appUpdateLineEl.classList.toggle('highlight', !!snapshot.app.updateAvailable)
  whisperUpdateLineEl.classList.toggle(
    'highlight',
    !!snapshot.whisper.updateAvailable && snapshot.whisper.installed
  )
  installAppUpdateBtn.classList.toggle('hidden', !snapshot.app.updateAvailable)
  installWhisperUpdateBtn.classList.toggle(
    'hidden',
    !(config.transcription_mode === 'local' && snapshot.whisper.updateAvailable && snapshot.whisper.installed)
  )
}

async function runUpdatesCheck(showStatus = false): Promise<void> {
  checkUpdatesBtn.disabled = true
  try {
    const snapshot = await checkAllUpdates(config.whisper_path || null)
    applyUpdatesUi(snapshot)
    if (showStatus) {
      const any =
        snapshot.app.updateAvailable ||
        (snapshot.whisper.updateAvailable && snapshot.whisper.installed)
      setStatus(any ? t(getLocale(), 'updatesCheckBtn') + ' ✓' : t(getLocale(), 'ready'))
    }
  } catch (e) {
    if (showStatus) setStatus(String(e), true)
  } finally {
    checkUpdatesBtn.disabled = false
  }
}

async function doTranscribe(
  wavPath: string,
  append = false,
  deleteRecordingAfter = false
): Promise<string> {
  if (!(await ensureWhisperReady())) return ''
  setStatus('Transkribiere...')
  const transcribeMeta =
    config.transcription_mode === 'local'
      ? {
          mode: 'local' as const,
          audioPath: wavPath,
          whisperPath: config.whisper_path,
          modelName: config.whisper_model || undefined,
          language: config.language || undefined
        }
      : {
          mode: 'api' as const,
          audioPath: wavPath,
          apiBase: config.api_base,
          language: config.language || undefined,
          callbackUrl: config.callback_url || undefined
        }
  console.info('[Quassel] Transkription start', transcribeMeta)
  try {
    let text: string
    if (config.transcription_mode === 'local') {
      syncLocalSelectionFromConfig()
      text = await transcribeWithLocal(
        wavPath,
        localSelection,
        config.language || undefined
      )
    } else {
      text = await invoke<string>('transcribe_audio', {
        audioPath: wavPath,
        apiBase: config.api_base,
        language: config.language || undefined,
        callbackUrl: config.callback_url || undefined
      })
    }
    console.info('[Quassel] Transkription ok', {
      zeichen: text.length,
      vorschau: text.length ? text.slice(0, 120) : ''
    })
    const existing = resultHasTranscript() ? (resultEl.textContent ?? '').trim() : ''
    const combined = append && existing ? `${existing} ${text}`.trim() : text
    setResult(combined)
    setStatus(append ? 'Segment fertig' : 'Fertig')
    if (config.direct_insert && text) {
      try {
        await writeText(text)
        await invoke('inject_text', { text: text })
        setStatus(append ? 'Segment eingefügt' : 'Eingefügt')
      } catch (e) {
        setStatus(`Einfügen fehlgeschlagen: ${e}`, true)
      }
    }
    return text
  } catch (e) {
    console.error('[Quassel] Transkription fehlgeschlagen', e, transcribeMeta)
    const msg = String(e)
    setStatus(msg, true)
    throw e
  } finally {
    if (deleteRecordingAfter && wavPath) {
      try {
        await invoke('remove_recording_file_if_safe', { path: wavPath })
      } catch {
        /* ignore */
      }
    }
  }
}

async function captureInjectTargetForRecording(): Promise<void> {
  if (!config.direct_insert) return
  try {
    await invoke('capture_inject_target')
  } catch {
    /* ignore */
  }
}

async function handleStartRecording() {
  if (isRecording) return
  try {
    await captureInjectTargetForRecording()
    await startRecording()
    isRecording = true
    recordBtn.classList.add('recording')
    recordBtn.textContent = t(getLocale(), 'stop')
    const mode = config.recording_mode || 'toggle'
    if (mode === 'continuous') {
      setResult('')
      setStatus('Continuous: Aufnahme läuft...')
      continuousIntervalId = setInterval(async () => {
        if (!isRecording || continuousSegmentBusy || stopRecordingInFlight) return
        continuousSegmentBusy = true
        try {
          const path = await stopRecordingSafe()
          if (path) await doTranscribe(path, true, true)
          if (!isRecording) return
          await startRecording()
          setStatus('Continuous: Aufnahme läuft...')
        } catch (e) {
          if (continuousIntervalId) clearInterval(continuousIntervalId)
          continuousIntervalId = null
          isRecording = false
          resetRecordButton()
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
  if (!isRecording || stopRecordingInFlight) return
  stopRecordingInFlight = true
  isRecording = false
  if (continuousIntervalId) {
    clearInterval(continuousIntervalId)
    continuousIntervalId = null
  }
  resetRecordButton()
  setStatus('Stoppe...')
  try {
    await waitForContinuousSegmentIdle()
    const path = await stopRecordingSafe()
    if (path) {
      await doTranscribe(path, true, true)
    } else {
      setStatus('Keine Aufnahme', true)
    }
  } catch (e) {
    const msg = String(e)
    if (config.recording_mode === 'continuous' && msg.includes('No recording')) {
      setStatus(t(getLocale(), 'ready'))
    } else {
      setStatus(msg, true)
    }
  } finally {
    stopRecordingInFlight = false
    resetRecordButton()
  }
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
    void refreshSystemCheck(settingsSystemCheckEl)
    void refreshWhisperStatus()
  }
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} MB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function progressStageLabel(stage?: string, loaded?: number, total?: number): string {
  const locale = getLocale()
  if (stage === 'download') {
    if (total != null && total > 0) {
      return `${formatBytes(loaded ?? 0)} / ${formatBytes(total)}`
    }
    if (loaded != null) {
      return `${formatBytes(loaded)}…`
    }
    return t(locale, 'progressDownload')
  }
  const map: Record<string, string> = {
    release: t(locale, 'progressRelease'),
    extract: t(locale, 'progressExtract'),
    save: t(locale, 'progressSave')
  }
  return map[stage ?? ''] ?? stage ?? t(locale, 'progressDownload')
}

function showDownloadProgress(
  percent: number | null,
  loaded?: number,
  total?: number,
  stage?: string,
  target: 'settings' | 'setup' = 'settings'
) {
  const box = target === 'setup' ? setupDownloadProgressEl : whisperDownloadProgressEl
  const fill = target === 'setup' ? setupProgressFillEl : whisperProgressFillEl
  const text = target === 'setup' ? setupProgressTextEl : whisperProgressTextEl
  box.classList.remove('hidden')
  text.textContent = progressStageLabel(stage, loaded, total)
  fill.style.width = percent != null ? `${Math.min(100, percent)}%` : '30%'
}

function hideDownloadProgress(target: 'settings' | 'setup' | 'both' = 'both') {
  if (target === 'settings' || target === 'both') {
    whisperDownloadProgressEl.classList.add('hidden')
    whisperProgressFillEl.style.width = '0%'
    whisperProgressTextEl.textContent = ''
  }
  if (target === 'setup' || target === 'both') {
    setupDownloadProgressEl.classList.add('hidden')
    setupProgressFillEl.style.width = '0%'
    setupProgressTextEl.textContent = ''
  }
}

let whisperInstalled = false

function engineDisplayName(locale: Locale, engineId: string): string {
  if (engineId === 'sherpa') return t(locale, 'engineNameSherpa')
  return t(locale, 'engineNameWhisper')
}

function updateWhisperButtons() {
  const locale = getLocale()
  whisperInstallBtn.textContent = whisperInstalled
    ? t(locale, 'whisperChangeBtn')
    : t(locale, 'whisperInstallBtn')
  whisperUninstallBtn.disabled = !whisperInstalled
  whisperInstallBtn.classList.toggle('download-btn--primary', !whisperInstalled)
}

async function refreshWhisperStatus() {
  try {
    syncLocalSelectionFromConfig()
    const { engineId: previewEngineId } = modelIdFromSelectValue(whisperInstallModelSelect.value)
    const statusSelection: LocalSelection = {
      ...localSelection,
      local_engine_id: config.local_engine_id || previewEngineId
    }
    const engineLabel = engineDisplayName(getLocale(), statusSelection.local_engine_id)
    const result = (await manageLocal('status', statusSelection)) as {
      installed?: boolean
      path?: string
      model?: string
      status?: { found?: boolean; execFound?: boolean; models?: string[]; error?: string }
    }

    whisperInstalled = !!result.installed
    const modelFile = result.model ?? result.status?.models?.[0] ?? ''
    if (result.path) config.whisper_path = result.path

    if (whisperInstalled && result.path) {
      if (modelFile) {
        config.local_model_id = normalizeLocalModelId(statusSelection.local_engine_id, modelFile)
        config.whisper_model = displayModelName(
          statusSelection.local_engine_id,
          config.local_model_id
        )
        applyConfigToModelSelect(
          whisperInstallModelSelect,
          statusSelection.local_engine_id,
          config.local_model_id
        )
      }
      const showModel = displayModelName(
        statusSelection.local_engine_id,
        modelFile || config.local_model_id
      )
      whisperStatusEl.textContent = t(getLocale(), 'localEngineInstalled')
        .replace('{engine}', engineLabel)
        .replace('{model}', showModel)
      whisperStatusEl.className = 'whisper-status ok'
    } else {
      const execOnly =
        !!result.status?.execFound && !(result.status?.models && result.status.models.length > 0)
      whisperStatusEl.textContent = execOnly
        ? t(getLocale(), 'localEnginePartial').replace('{engine}', engineLabel)
        : t(getLocale(), 'localEngineMissing').replace('{engine}', engineLabel)
      whisperStatusEl.className = execOnly ? 'whisper-status err' : 'whisper-status'
    }
    updateWhisperButtons()
    void runUpdatesCheck(false)
  } catch {
    whisperInstalled = false
    whisperStatusEl.textContent = '✗ Status konnte nicht geladen werden'
    whisperStatusEl.className = 'whisper-status err'
    updateWhisperButtons()
  }
}

async function runWhisperManage(action: 'install' | 'change_model' | 'uninstall') {
  const locale = getLocale()
  const model = whisperInstallModelSelect.value
  const { engineId: selectEngineId, modelId: selectModelId } = modelIdFromSelectValue(model)
  whisperInstallBtn.disabled = true
  whisperUninstallBtn.disabled = true
  showDownloadProgress(null)
  try {
    syncLocalSelectionFromConfig()
    if (action === 'uninstall') {
      const engineLabel = engineDisplayName(locale, localSelection.local_engine_id)
      if (
        !confirm(t(locale, 'localUninstallConfirm').replace('{engine}', engineLabel))
      ) {
        return
      }
      whisperStatusEl.textContent = t(locale, 'localUninstalling')
      await manageLocal('uninstall', localSelection)
      config.whisper_path = ''
      config.whisper_model = ''
      whisperStatusEl.textContent = t(locale, 'localEngineMissing').replace('{engine}', engineLabel)
      whisperStatusEl.className = 'whisper-status'
      whisperInstalled = false
    } else {
      const manageAction = whisperInstalled ? 'change_model' : 'install'
      whisperStatusEl.textContent = manageAction === 'install' ? 'Installation läuft...' : 'Modell wird gewechselt...'
      config.local_engine_id = selectEngineId
      config.local_model_id = selectModelId
      localSelection = localSelectionFromConfig(config)
      const result = (await (manageAction === 'install'
        ? lt.install(selectEngineId, selectModelId)
        : manageLocal('change_model', localSelection, selectModelId))) as {
        path?: string
        model?: string
        modelName?: string
      }
      config.whisper_path = result.path ?? ''
      const rawModel = result.model ?? result.modelName ?? selectModelId
      config.local_model_id = normalizeLocalModelId(selectEngineId, rawModel)
      config.whisper_model = displayModelName(selectEngineId, config.local_model_id)
      const engineLabel = engineDisplayName(locale, selectEngineId)
      whisperStatusEl.textContent = t(locale, 'localEngineInstalled')
        .replace('{engine}', engineLabel)
        .replace('{model}', config.whisper_model)
      whisperStatusEl.className = 'whisper-status ok'
      whisperInstalled = true
    }
    await saveConfig({
      whisper_path: config.whisper_path,
      whisper_model: config.whisper_model,
      local_engine_id: config.local_engine_id,
      local_model_id: config.local_model_id
    })
    updateWhisperButtons()
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
  } finally {
    hideDownloadProgress('settings')
    updateWhisperButtons()
    void runUpdatesCheck(false)
  }
}

transcriptionModeSelect.addEventListener('change', () => {
  updateTranscriptionModeUI()
  void runUpdatesCheck(false)
})

whisperInstallBtn.addEventListener('click', () => {
  void runWhisperManage(whisperInstalled ? 'change_model' : 'install')
})

whisperUninstallBtn.addEventListener('click', () => {
  void runWhisperManage('uninstall')
})

whisperInstallModelSelect.addEventListener('change', () => {
  const { engineId, modelId } = modelIdFromSelectValue(whisperInstallModelSelect.value)
  config.local_engine_id = engineId
  config.local_model_id = modelId
  localSelection = localSelectionFromConfig(config)
  void refreshWhisperStatus()
})

checkUpdatesBtn.addEventListener('click', () => {
  void runUpdatesCheck(true)
})

installAppUpdateBtn.addEventListener('click', async () => {
  installAppUpdateBtn.disabled = true
  try {
    const outcome = await installAppUpdate(undefined, ({ stage, percent }) => {
      showDownloadProgress(percent ?? null, undefined, undefined, stage ?? 'download')
    })
    if (outcome === 'browser') {
      setStatus(t(getLocale(), 'updateAppInstallBtn') + ' → Browser')
    }
    await runUpdatesCheck(false)
  } catch (e) {
    setStatus(String(e), true)
  } finally {
    hideDownloadProgress('settings')
    installAppUpdateBtn.disabled = false
  }
})

installWhisperUpdateBtn.addEventListener('click', async () => {
  installWhisperUpdateBtn.disabled = true
  whisperInstallBtn.disabled = true
  showDownloadProgress(null, 0, undefined, 'release')
  try {
    whisperStatusEl.textContent = progressStageLabel('download')
    await installWhisperBinaries(config.whisper_path || null, config.local_engine_id || 'whisper')
    await refreshWhisperStatus()
    await runUpdatesCheck(false)
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
  } finally {
    hideDownloadProgress('settings')
    installWhisperUpdateBtn.disabled = false
    whisperInstallBtn.disabled = false
  }
})

function updateSetupModeUI() {
  const mode = setupTranscriptionMode.value
  const local = mode === 'local'
  setupWhisperBlock.classList.toggle('hidden', !local)
  setupApiBlock.classList.toggle('hidden', local)
  if (local) {
    void refreshSystemCheck(setupSystemCheckEl)
  }
}

setupTranscriptionMode.addEventListener('change', updateSetupModeUI)

async function runFirstTimeSetup(): Promise<void> {
  setupOverlay.classList.remove('hidden')
  setupApiBaseInput.value = config.api_base || defaults.api_base
  updateSetupModeUI()
  applyLocale(getLocale())
}

async function completeSetup(): Promise<void> {
  const locale = getLocale()
  const mode = setupTranscriptionMode.value as 'local' | 'api'
  setupContinueBtn.disabled = true
  setupStatusEl.className = 'setup-status'
  try {
    if (mode === 'api') {
      config.transcription_mode = 'api'
      config.api_base = setupApiBaseInput.value.trim() || defaults.api_base
      setupStatusEl.textContent = t(locale, 'setupApiHint')
    } else {
      config.transcription_mode = 'local'
      transcriptionModeSelect.value = 'local'
      setupStatusEl.textContent = t(locale, 'setupInstallingLocal')
      const { engineId, modelId } = modelIdFromSelectValue(setupWhisperModel.value)
      config.local_engine_id = engineId
      config.local_model_id = modelId
      const result = (await lt.install(engineId, modelId)) as {
        path?: string
        modelName?: string
        model?: string
      }
      config.whisper_path = result.path ?? ''
      config.whisper_model =
        result.modelName ?? result.model ?? modelId.replace(/\.bin$/, '')
      localSelection = localSelectionFromConfig(config)
      whisperInstalled = true
      setupStatusEl.textContent = `✓ ${result.model}`
    }
    config.setup_complete = true
    apiBaseInput.value = config.api_base
    transcriptionModeSelect.value = config.transcription_mode
    await saveConfig(config)
    setupOverlay.classList.add('hidden')
    updateTranscriptionModeUI()
    if (mode === 'local') {
      await refreshWhisperStatus()
    }
    await registerAppHotkey()
  } catch (e) {
    setupStatusEl.textContent = `${t(locale, 'setupError')}: ${String(e)}`
    setupStatusEl.className = 'setup-status err'
  } finally {
    hideDownloadProgress('setup')
    setupContinueBtn.disabled = false
  }
}

setupContinueBtn.addEventListener('click', () => {
  void completeSetup()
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
  const opening = settingsPanel.classList.contains('hidden')
  settingsPanel.classList.toggle('hidden')
  if (opening && transcriptionModeSelect.value === 'local') {
    void refreshSystemCheck(settingsSystemCheckEl)
  }
})

settingsCloseBtn.addEventListener('click', () => {
  if (hotkeyDetectActive) stopHotkeyDetect(false)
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
    hotkey: readHotkeyFromInputs() || defaults.hotkey,
    transcription_mode: transcriptionModeSelect.value,
    recording_mode: recordingModeSelect.value,
    whisper_path: config.whisper_path,
    whisper_model: config.whisper_model,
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
  if (hotkeyDetectActive) stopHotkeyDetect(true)
  await applyAndSaveSettings()
  settingsPanel.classList.add('hidden')
})

/** Modifier oder Taste aus keydown lesen (Tauri-Format). */
function captureKeyPart(e: KeyboardEvent, modifiersOnly: boolean): string | null {
  const isMac = /Mac|iPod|iPhone|iPad/.test(navigator.platform)
  if (modifiersOnly) {
    const mods: string[] = []
    if (e.ctrlKey) mods.push('Control')
    if (e.altKey) mods.push('Alt')
    if (e.shiftKey) mods.push('Shift')
    if (e.metaKey) mods.push(isMac ? 'CommandOrControl' : 'Meta')
    return mods.length ? mods.join('+') : null
  }
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return null

  const code = e.code
  const key = e.key
  if (code.startsWith('Digit')) return code.slice(-1)
  if (code.startsWith('Numpad')) return code.slice(6)
  if (code.startsWith('Key') && key.length === 1) return key.toUpperCase()
  if (code.startsWith('F') && /^F[1-9]\d?$/.test(code)) return code
  if (key === ' ') return 'Space'
  if (['Enter', 'Tab', 'Escape', 'Backspace', 'Delete'].includes(key)) return key
  if (key.length === 1) return key.toUpperCase()
  return null
}

function readModifiersFromEvent(e: KeyboardEvent): string {
  const isMac =
    /Mac|iPod|iPhone|iPad/.test(navigator.userAgent) || navigator.platform.includes('Mac')
  const mods: string[] = []
  if (e.ctrlKey) mods.push('Control')
  if (e.altKey) mods.push('Alt')
  if (e.shiftKey) mods.push('Shift')
  if (e.metaKey) mods.push(isMac ? 'CommandOrControl' : 'Meta')
  return mods.join('+')
}

function applyCapturedHotkeyFromEvent(e: KeyboardEvent) {
  const mods = readModifiersFromEvent(e)
  const key = captureKeyPart(e, false)
  if (mods) hotkeyModInput.value = mods
  if (key) hotkeyKeyInput.value = key
}

function setHotkeyDetectActive(active: boolean) {
  hotkeyDetectActive = active
  hotkeyBlockEl.classList.toggle('hotkey-block--detecting', active)
  hotkeyModInput.dataset.recording = String(active)
  hotkeyKeyInput.dataset.recording = String(active)
  hotkeyDetectBtn.classList.toggle('download-btn--primary', active)
  hotkeyDetectBtn.setAttribute('aria-pressed', String(active))
  if (active) {
    hotkeyDetectHintEl.hidden = false
    hotkeyDetectHintEl.textContent = t(getLocale(), 'hotkeyDetectHint')
  } else {
    hotkeyDetectHintEl.hidden = true
    hotkeyDetectHintEl.textContent = ''
  }
  applyHotkeyDetectButtonLabel()
}

function onHotkeyDetectKeydown(e: KeyboardEvent) {
  if (!hotkeyDetectActive) return
  if (e.key === 'Escape') {
    e.preventDefault()
    stopHotkeyDetect(false)
    return
  }
  applyCapturedHotkeyFromEvent(e)
  const key = captureKeyPart(e, false)
  if (key || readModifiersFromEvent(e)) {
    e.preventDefault()
    e.stopPropagation()
  }
}

function startHotkeyDetect() {
  hotkeyDetectSnapshot = readHotkeyFromInputs()
  setHotkeyDetectActive(true)
  window.addEventListener('keydown', onHotkeyDetectKeydown, true)
}

function stopHotkeyDetect(save: boolean) {
  window.removeEventListener('keydown', onHotkeyDetectKeydown, true)
  if (!save) {
    applyHotkeyToInputs(hotkeyDetectSnapshot || config.hotkey)
  }
  setHotkeyDetectActive(false)
  if (save) {
    const combo = readHotkeyFromInputs()
    const { key } = parseHotkey(combo)
    if (!key) {
      applyHotkeyToInputs(hotkeyDetectSnapshot || config.hotkey)
      return
    }
    void applyAndSaveSettings()
  }
}

function setupHotkeyDetect() {
  hotkeyDetectBtn.addEventListener('click', () => {
    if (hotkeyDetectActive) {
      stopHotkeyDetect(true)
    } else {
      startHotkeyDetect()
    }
  })
}

setupHotkeyDetect()

// Auto-Save: Einstellungen bei jeder Änderung speichern
for (const el of [apiBaseInput, callbackInput]) {
  el.addEventListener('change', () => applyAndSaveSettings())
  el.addEventListener('blur', () => applyAndSaveSettings())
}
for (const el of [languageInput, transcriptionModeSelect, recordingModeSelect, directInsertCheckbox]) {
  el.addEventListener('change', () => applyAndSaveSettings())
}
if (themeSelect) themeSelect.addEventListener('change', () => applyAndSaveSettings())
if (localeSelect) localeSelect.addEventListener('change', () => applyAndSaveSettings())

async function init() {
  const onLtProgress = (ev: { payload: { stage: string; loaded?: number; total?: number; percent?: number } }) => {
    const { stage, loaded = 0, total, percent } = ev.payload
    const target = setupOverlay.classList.contains('hidden') ? 'settings' : 'setup'
    showDownloadProgress(percent ?? null, loaded, total, stage, target)
  }
  listen('local-transcribe://progress', onLtProgress).catch(() => {})
  listen('whisper-download-progress', onLtProgress).catch(() => {})
  try {
    store = await Store.load('quassel-config.json')
    config = await loadConfig()
  } catch (e) {
    console.warn('Store nicht geladen:', e)
    config = { ...defaults }
  }
  try {
    await loadCatalogUi()
  } catch (e) {
    console.warn('Katalog/Empfehlung:', e)
  }
  apiBaseInput.value = config.api_base
  callbackInput.value = config.callback_url
  languageInput.value = config.language
  applyHotkeyToInputs(config.hotkey)
  directInsertCheckbox.checked = config.direct_insert
  transcriptionModeSelect.value = config.transcription_mode
  recordingModeSelect.value = config.recording_mode || 'toggle'
  applyConfigToModelSelect(
    whisperInstallModelSelect,
    config.local_engine_id || 'whisper',
    config.local_model_id ||
      normalizeLocalModelId(
        config.local_engine_id || 'whisper',
        config.whisper_model || 'ggml-base'
      )
  )
  if (themeSelect) themeSelect.value = config.theme || ''
  if (localeSelect) localeSelect.value = config.locale || 'de'
  applyTheme(config.theme || '')
  applyLocale(getLocale())
  const appVersionEl = document.getElementById('app-version')
  if (appVersionEl) {
    try {
      const v = await getVersion()
      appVersionEl.textContent = t(getLocale(), 'appVersion').replace('{version}', v)
    } catch {
      appVersionEl.textContent = ''
    }
  }
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    if (!config.theme) applyTheme('')
  })
  updateTranscriptionModeUI()

  if (!config.setup_complete) {
    await runFirstTimeSetup()
    updateSetupModeUI()
    setResult('')
    return
  }

  await syncWhisperPath()
  if (config.transcription_mode === 'local') {
    await refreshWhisperStatus()
    if (!whisperInstalled) {
      settingsPanel.classList.remove('hidden')
      updateTranscriptionModeUI()
    }
  }

  void runUpdatesCheck(false)

  await registerAppHotkey()
  setResult('')
}

async function registerAppHotkey() {
  if (config.hotkey) {
    currentHotkey = config.hotkey
    try {
      const mode = config.recording_mode || 'toggle'
      await register(config.hotkey, (event) => {
        if (mode === 'push_to_talk') {
          if (event.state === 'Pressed') void captureInjectTargetForRecording().then(() => handleStartRecording())
          else if (event.state === 'Released') void handleStopRecording()
        } else {
          if (event.state === 'Pressed') {
            if (!isRecording) {
              void captureInjectTargetForRecording().then(() => recordBtn.click())
            } else {
              void handleStopRecording()
            }
          }
        }
      })
      setStatus(`${t(getLocale(), 'ready')} (Hotkey: ${config.hotkey})`)
    } catch (e) {
      console.warn('Hotkey:', e)
      setStatus(`${t(getLocale(), 'ready')} (Hotkey nicht registriert)`)
    }
  } else {
    setStatus(t(getLocale(), 'ready'))
  }
}

document.addEventListener('DOMContentLoaded', () => {
  setTimeout(init, 200)
})
