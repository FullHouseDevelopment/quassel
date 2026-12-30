/**
 * Quassel - Speech-to-Text mit Tauri
 */
import './style.css'
import {
  isKnownMessage,
  isLocale,
  languageLabel,
  localeNativeName,
  LOCALES,
  t,
  type Locale
} from './i18n'
import {
  checkAllUpdates,
  formatAppUpdateLine,
  formatWhisperUpdateLine,
  installAppUpdate,
  installWhisperBinaries
} from './updates'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { listen } from '@tauri-apps/api/event'
import { LogicalSize } from '@tauri-apps/api/dpi'
import { getCurrentWindow } from '@tauri-apps/api/window'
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
import {
  appendProtocolSegment,
  appendProtocolTranslationTail,
  formatProtocolText,
  protocolHasContent
} from './protocol'
import { promptSaveProtocolOnQuit, saveProtocolToFile } from './protocol-save'
import {
  TRANSLATION_LANGUAGES,
  detectTranslationLanguage,
  ensureTranslator,
  isTranslationLoadCancelled,
  isTranslationLanguage,
  reloadTranslator,
  resolveTranslationSource,
  translateCompletedText,
  translateFullText,
  translationNeeded,
  type TranslationProgress
} from './translation'

let store: Store

interface Config {
  api_base: string
  output_api_port: number
  callback_url: string
  hotkey: string
  language: string
  output_language: string
  recording_mode: string
  transcription_mode: string
  whisper_path: string
  whisper_model: string
  local_engine_id: string
  local_model_id: string
  direct_insert: boolean
  translate_enabled: boolean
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
  output_language: '',
  recording_mode: 'toggle',
  transcription_mode: 'api',
  whisper_path: '',
  whisper_model: '',
  local_engine_id: 'whisper',
  local_model_id: 'ggml-base.bin',
  direct_insert: false,
  translate_enabled: false,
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
  if (
    !merged.setup_complete &&
    (merged.transcription_mode === 'api' ||
      merged.whisper_path ||
      merged.local_model_id ||
      merged.locale !== defaults.locale)
  ) {
    merged.setup_complete = true
    void saveConfig({ setup_complete: true })
  }
  const local = await migrateLocalConfig(merged)
  merged.local_engine_id = local.local_engine_id
  merged.local_model_id = local.local_model_id
  merged.whisper_model = displayModelName(merged.local_engine_id, merged.local_model_id)
  if (local.whisper_path !== merged.whisper_path) {
    merged.whisper_path = local.whisper_path
    void saveConfig({ whisper_path: merged.whisper_path })
  }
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
  return isLocale(config.locale) ? config.locale : 'de'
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
  document.documentElement.lang = locale
  document.querySelectorAll<HTMLElement>('[data-i18n]').forEach((el) => {
    const key = el.getAttribute('data-i18n')
    if (key) el.textContent = t(locale, key)
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-placeholder]').forEach((el) => {
    const key = el.getAttribute('data-i18n-placeholder')
    if (!key) return
    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
      el.placeholder = t(locale, key)
    }
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-opt]').forEach((el) => {
    const key = el.getAttribute('data-i18n-opt')
    if (key) el.textContent = t(locale, key)
  })
  document.querySelectorAll<HTMLElement>('[data-i18n-title]').forEach((el) => {
    const key = el.getAttribute('data-i18n-title')
    if (key) {
      const label = t(locale, key)
      el.setAttribute('title', label)
      if (el.hasAttribute('aria-label')) el.setAttribute('aria-label', label)
    }
  })
  if (resultDisplayMode === 'last') {
    if (resultEl.classList.contains('empty') && isKnownMessage(resultEl.textContent, 'resultEmpty')) {
      resultEl.textContent = t(locale, 'resultEmpty')
    }
    if (
      translationResultEl.classList.contains('empty') &&
      isKnownMessage(translationResultEl.textContent, 'translationEmpty')
    ) {
      translationResultEl.textContent = t(locale, 'translationEmpty')
    }
  } else {
    renderProtocolView()
  }
  syncProtocolSaveButton()
  const settingsClose = document.getElementById('settings-close')
  if (settingsClose) {
    settingsClose.setAttribute('title', t(locale, 'close'))
    settingsClose.setAttribute('aria-label', t(locale, 'close'))
  }
  if (isKnownMessage(statusEl.textContent, 'ready')) {
    statusEl.textContent = t(locale, 'ready')
  }
  updateWhisperButtons()
  applyHotkeyDetectButtonLabel()
  populateLocaleSelect()
  populateTranscriptionLanguageSelect()
  populateOutputLanguageSelect()
  populateTranslateLanguageSelects()
  refreshTranslationStatus()
  updateTranslateButton()
  applyTheme(config.theme || '')
}
let isRecording = false
let stopRecordingInFlight = false
let currentHotkey: string | null = null
let continuousIntervalId: ReturnType<typeof setInterval> | null = null
let continuousSegmentBusy = false
const CONTINUOUS_SEGMENT_SECONDS = 8
const STOP_RECORDING_TIMEOUT_MS = 20_000
let translationSourceBuffer = ''
let translationModelReady = false
let translationLoadRunning = false
let translationBusy = false
let translateEnabled = false
let translationRunId = 0
type ResultDisplayMode = 'last' | 'protocol'
let resultDisplayMode: ResultDisplayMode = 'last'
let lastSegmentOriginal = ''
let lastSegmentTranslation = ''
let splitSizeBefore: { width: number; height: number } | null = null
const SPLIT_MIN_WIDTH = 1100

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
const translationResultEl = document.getElementById('translation-result')!
const viewLastBtn = document.getElementById('view-last-btn') as HTMLButtonElement
const viewProtocolBtn = document.getElementById('view-protocol-btn') as HTMLButtonElement
const saveProtocolBtn = document.getElementById('save-protocol-btn') as HTMLButtonElement
const originalPaneTitleEl = document.querySelector('#original-header .pane-title') as HTMLElement
const translationPaneEl = document.getElementById('translation-pane')!
const originalHeaderEl = document.getElementById('original-header')!
const translateBtn = document.getElementById('translate-btn') as HTMLButtonElement
const translateSourceInput = document.getElementById('translate-source') as HTMLSelectElement
const translateTargetInput = document.getElementById('translate-target') as HTMLSelectElement
const translationCloseBtn = document.getElementById('translation-close') as HTMLButtonElement
const injectTranslationBtn = document.getElementById('inject-translation-btn') as HTMLButtonElement
const recordBtn = document.getElementById('record-btn')!
const fileBtn = document.getElementById('file-btn')!
const injectBtn = document.getElementById('inject-btn') as HTMLButtonElement
const settingsBtn = document.getElementById('settings-btn')!
const settingsPanel = document.getElementById('settings-panel')!
const settingsCloseBtn = document.getElementById('settings-close')!
const apiBaseInput = document.getElementById('api-base') as HTMLInputElement
const callbackInput = document.getElementById('callback-url') as HTMLInputElement
const languageInput = document.getElementById('language') as HTMLSelectElement
const outputLanguageInput = document.getElementById('output-language') as HTMLSelectElement
const translationStatusEl = document.getElementById('translation-status')!
const translationInstallBtn = document.getElementById('translation-install-btn') as HTMLButtonElement
const translationReloadBtn = document.getElementById('translation-reload-btn') as HTMLButtonElement
const quitAppBtn = document.getElementById('quit-app-btn') as HTMLButtonElement
const translationDownloadProgressEl = document.getElementById('translation-download-progress')!
const translationProgressFillEl = document.getElementById('translation-progress-fill') as HTMLElement
const translationProgressTextEl = document.getElementById('translation-progress-text')!
const mainTranslationProgressEl = document.getElementById('main-translation-progress')!
const mainTranslationProgressFillEl = document.getElementById('main-translation-progress-fill') as HTMLElement
const mainTranslationProgressTextEl = document.getElementById('main-translation-progress-text')!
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

const TRANSCRIPTION_LANGUAGE_CODES = [
  'de',
  'en',
  'zh',
  'es',
  'hi',
  'ar',
  'pt',
  'ru',
  'ja',
  'fr',
  'bn',
  'ko',
  'vi',
  'tr',
  'id',
  'th',
  'it',
  'nl',
  'pl'
]

function populateLocaleSelect() {
  if (!localeSelect) return
  const current = localeSelect.value || config.locale || 'de'
  localeSelect.innerHTML = ''
  for (const code of LOCALES) {
    const opt = document.createElement('option')
    opt.value = code
    opt.textContent = localeNativeName(code)
    localeSelect.appendChild(opt)
  }
  localeSelect.value = isLocale(current) ? current : 'de'
}

function populateTranscriptionLanguageSelect() {
  if (!languageInput) return
  const locale = getLocale()
  const current = languageInput.value || config.language || ''
  languageInput.innerHTML = ''
  const auto = document.createElement('option')
  auto.value = ''
  auto.textContent = t(locale, 'languageAuto')
  languageInput.appendChild(auto)
  const limited = document.createElement('option')
  limited.value = 'auto:de,en'
  limited.textContent = t(locale, 'languageAutoLimited')
  languageInput.appendChild(limited)
  for (const code of TRANSCRIPTION_LANGUAGE_CODES) {
    const opt = document.createElement('option')
    opt.value = code
    opt.textContent = languageLabel(code, locale)
    languageInput.appendChild(opt)
  }
  languageInput.value = [...languageInput.options].some((opt) => opt.value === current) ? current : ''
}

function fillLanguageSelect(select: HTMLSelectElement, current: string, includeEmpty = false) {
  const locale = getLocale()
  select.innerHTML = ''
  if (includeEmpty) {
    const same = document.createElement('option')
    same.value = ''
    same.textContent = t(locale, 'outputLanguageSame')
    select.appendChild(same)
  }
  for (const lang of TRANSLATION_LANGUAGES) {
    const opt = document.createElement('option')
    opt.value = lang.code
    opt.textContent = languageLabel(lang.code, locale)
    select.appendChild(opt)
  }
  if (current && [...select.options].some((opt) => opt.value === current)) {
    select.value = current
  }
}

function populateOutputLanguageSelect() {
  if (!outputLanguageInput) return
  const current = outputLanguageInput.value || config.output_language || ''
  fillLanguageSelect(outputLanguageInput, current, true)
}

function populateTranslateLanguageSelects() {
  if (!translateSourceInput || !translateTargetInput) return
  const source = translateSourceInput.value || defaultTranslateSource()
  const target = translateTargetInput.value || defaultTranslateTarget(source)
  fillLanguageSelect(translateSourceInput, source)
  fillLanguageSelect(translateTargetInput, target)
}

function refreshTranslationStatus() {
  if (!translationStatusEl) return
  const locale = getLocale()
  translationInstallBtn.disabled = translationModelReady || translationLoadRunning
  translationReloadBtn.disabled = !translationModelReady || translationLoadRunning
  translationStatusEl.textContent = translationModelReady
    ? t(locale, 'translationReady')
    : t(locale, 'translationMissing')
}

function showTranslationProgress(progress: TranslationProgress) {
  const label = progressStageLabel(progress.stage, progress.loaded, progress.total)
  const width = progress.percent != null ? `${Math.min(100, progress.percent)}%` : '30%'
  translationDownloadProgressEl.classList.remove('hidden')
  translationProgressTextEl.textContent = label
  translationProgressFillEl.style.width = width
  mainTranslationProgressEl.classList.remove('hidden')
  mainTranslationProgressTextEl.textContent = label
  mainTranslationProgressFillEl.style.width = width
}

function hideTranslationProgress() {
  translationDownloadProgressEl.classList.add('hidden')
  translationProgressFillEl.style.width = '0%'
  translationProgressTextEl.textContent = ''
  mainTranslationProgressEl.classList.add('hidden')
  mainTranslationProgressFillEl.style.width = '0%'
  mainTranslationProgressTextEl.textContent = ''
}

function currentTranslationSource(): string | null {
  const engine =
    config.transcription_mode === 'local' ? config.local_engine_id || 'whisper' : 'whisper'
  return resolveTranslationSource(config.language, engine)
}

function panelTranslationSource(): string | null {
  const selected = translateSourceInput?.value?.trim().toLowerCase() ?? ''
  if (isTranslationLanguage(selected)) return selected
  const fromSettings = currentTranslationSource()
  if (fromSettings) return fromSettings
  return detectTranslationLanguage(getOriginalText())
}

function panelTranslationTarget(): string {
  const selected = translateTargetInput?.value?.trim().toLowerCase() ?? ''
  if (isTranslationLanguage(selected)) return selected
  return config.output_language.trim().toLowerCase()
}

function translationActive(): boolean {
  if (!translateEnabled) return false
  return translationNeeded(panelTranslationSource(), panelTranslationTarget())
}

function updateTranslateButton() {
  translateBtn.classList.toggle('active', translateEnabled)
  translateBtn.setAttribute('aria-pressed', String(translateEnabled))
  translateBtn.disabled = translationBusy && translateEnabled
}

function assertTranslationReady(): boolean {
  if (!translateEnabled) return true
  const locale = getLocale()
  if (config.transcription_mode === 'local' && (config.local_engine_id || 'whisper') === 'sherpa') {
    const lang = config.language.trim().toLowerCase()
    if (lang && lang !== 'en') {
      setStatus(t(locale, 'translationSherpaOnlyEn'), true)
      return false
    }
  }
  const source = panelTranslationSource()
  if (!source) {
    const raw = config.language.trim()
    setStatus(
      t(locale, raw && !raw.startsWith('auto') ? 'translationUnsupportedSource' : 'translationNeedSource'),
      true
    )
    settingsPanel.classList.remove('hidden')
    return false
  }
  return true
}

async function reloadTranslationModel(): Promise<void> {
  const locale = getLocale()
  if (translationLoadRunning) {
    setStatus(t(locale, 'translationReloadBusy'), true)
    return
  }
  translationModelReady = false
  refreshTranslationStatus()
  await runTranslationModelLoad(() =>
    reloadTranslator((progress) => showTranslationProgress(progress))
  )
}

async function loadTranslationModel(): Promise<void> {
  await runTranslationModelLoad(() =>
    ensureTranslator((progress) => showTranslationProgress(progress))
  )
}

async function runTranslationModelLoad(loader: () => Promise<unknown>): Promise<void> {
  const locale = getLocale()
  if (translationLoadRunning) {
    setStatus(t(locale, 'translationReloadBusy'), true)
    return
  }
  translationLoadRunning = true
  translationInstallBtn.disabled = true
  translationReloadBtn.disabled = true
  setStatus(t(locale, 'translationLoading'))
  try {
    await loader()
    translationModelReady = true
    hideTranslationProgress()
    refreshTranslationStatus()
    setStatus(t(locale, 'translationReady'))
  } catch (e) {
    if (isTranslationLoadCancelled(e)) {
      hideTranslationProgress()
      refreshTranslationStatus()
      return
    }
    translationModelReady = false
    hideTranslationProgress()
    refreshTranslationStatus()
    setStatus(String(e), true)
    throw e
  } finally {
    translationLoadRunning = false
    refreshTranslationStatus()
  }
}

async function applyTranslationIfNeeded(
  sourceText: string,
  flush: boolean
): Promise<string> {
  if (!translationActive()) return sourceText
  const source = panelTranslationSource()
  const target = panelTranslationTarget()
  if (!source || !target) return sourceText
  translationSourceBuffer = `${translationSourceBuffer} ${sourceText}`.trim()
  if (!translationSourceBuffer) return ''
  setStatus(t(getLocale(), translationModelReady ? 'translationWorking' : 'translationLoading'))
  const { translated, rest } = await translateCompletedText(
    translationSourceBuffer,
    flush,
    source,
    target,
    (progress) => showTranslationProgress(progress)
  )
  translationModelReady = true
  hideTranslationProgress()
  refreshTranslationStatus()
  translationSourceBuffer = rest
  return translated
}

function syncProtocolSaveButton() {
  saveProtocolBtn.disabled = !protocolHasContent()
}

function renderLastSegmentView() {
  if (originalPaneTitleEl) {
    originalPaneTitleEl.textContent = t(getLocale(), 'originalLabel')
  }
  injectTranslationBtn.classList.remove('hidden')
  if (translateEnabled) {
    translationPaneEl.classList.remove('hidden')
    originalHeaderEl.classList.remove('hidden')
  }
  setResult(lastSegmentOriginal)
  setTranslationResult(lastSegmentTranslation)
}

function renderProtocolView() {
  if (originalPaneTitleEl) {
    originalPaneTitleEl.textContent = t(getLocale(), 'viewProtocol')
  }
  translationPaneEl.classList.add('hidden')
  originalHeaderEl.classList.remove('hidden')
  injectTranslationBtn.classList.add('hidden')
  const text = formatProtocolText(true)
  resultEl.textContent = text || t(getLocale(), 'protocolEmpty')
  resultEl.classList.toggle('empty', !text)
  injectBtn.disabled = !text
}

function setResultDisplayMode(mode: ResultDisplayMode) {
  resultDisplayMode = mode
  viewLastBtn.classList.toggle('active', mode === 'last')
  viewProtocolBtn.classList.toggle('active', mode === 'protocol')
  if (mode === 'protocol') {
    void resizeForSplit(false)
    renderProtocolView()
  } else {
    renderLastSegmentView()
    if (translateEnabled) void resizeForSplit(true)
  }
}

function injectableMainText(): string {
  if (resultDisplayMode === 'protocol') {
    return formatProtocolText(true)
  }
  return getOriginalText()
}

function setResult(text: string) {
  const trimmed = text.trim()
  resultEl.textContent = trimmed || t(getLocale(), 'resultEmpty')
  resultEl.classList.toggle('empty', !trimmed)
  const injectOk =
    resultDisplayMode === 'protocol' ? Boolean(formatProtocolText(true)) : Boolean(trimmed)
  injectBtn.disabled = !injectOk
  updateTranslateButton()
}

function getOriginalText(): string {
  return lastSegmentOriginal.trim()
}

function resultHasTranscript(): boolean {
  const cur = getOriginalText()
  return cur.length > 0
}

function getTranslationText(): string {
  return lastSegmentTranslation.trim()
}

function setTranslationResult(text: string) {
  const trimmed = text.trim()
  translationResultEl.textContent = trimmed || t(getLocale(), 'translationEmpty')
  translationResultEl.classList.toggle('empty', !trimmed)
  injectTranslationBtn.disabled = !trimmed
}

function clearTranslationResult() {
  setTranslationResult('')
}

function defaultTranslateSource(): string {
  const fromSettings = currentTranslationSource()
  if (fromSettings) return fromSettings
  const detected = detectTranslationLanguage(getOriginalText())
  if (detected) return detected
  const raw = config.language.trim().toLowerCase()
  if (isTranslationLanguage(raw)) return raw
  return getLocale()
}

function defaultTranslateTarget(source: string): string {
  const configured = config.output_language.trim().toLowerCase()
  if (configured && isTranslationLanguage(configured) && configured !== source) return configured
  return source === 'en' ? 'de' : 'en'
}

function translationSplitOpen(): boolean {
  return !translationPaneEl.classList.contains('hidden')
}

async function resizeForSplit(open: boolean) {
  try {
    const win = getCurrentWindow()
    const factor = await win.scaleFactor()
    const logical = (await win.innerSize()).toLogical(factor)
    if (open) {
      if (!splitSizeBefore) splitSizeBefore = { width: logical.width, height: logical.height }
      if (logical.width < SPLIT_MIN_WIDTH) {
        await win.setSize(new LogicalSize(SPLIT_MIN_WIDTH, logical.height))
      }
    } else if (splitSizeBefore) {
      await win.setSize(new LogicalSize(splitSizeBefore.width, splitSizeBefore.height))
      splitSizeBefore = null
    }
  } catch {
    /* Browser-Vorschau ohne Tauri-Fenster */
  }
}

async function openTranslationSplit() {
  const wasOpen = translationSplitOpen()
  originalHeaderEl.classList.remove('hidden')
  translationPaneEl.classList.remove('hidden')
  if (!wasOpen) {
    const source = defaultTranslateSource()
    fillLanguageSelect(translateSourceInput, source)
    fillLanguageSelect(translateTargetInput, defaultTranslateTarget(source))
  } else {
    populateTranslateLanguageSelects()
  }
  await resizeForSplit(true)
}

async function closeTranslationSplit() {
  translationPaneEl.classList.add('hidden')
  originalHeaderEl.classList.add('hidden')
  await resizeForSplit(false)
}

function showLastTranscription(original: string, translation?: string) {
  lastSegmentOriginal = original.trim()
  lastSegmentTranslation = translation?.trim() ?? ''
  syncProtocolSaveButton()
  if (resultDisplayMode === 'protocol') {
    renderProtocolView()
    return
  }
  setResult(lastSegmentOriginal)
  setTranslationResult(lastSegmentTranslation)
}

async function translateCurrentText() {
  if (!translateEnabled) return
  const text = getOriginalText()
  const locale = getLocale()
  if (!text) {
    setStatus(t(locale, 'ready'))
    return
  }
  const runId = ++translationRunId
  translationBusy = true
  updateTranslateButton()
  await openTranslationSplit()
  const source = translateSourceInput.value || defaultTranslateSource()
  const target = translateTargetInput.value || defaultTranslateTarget(source)
  if (!isTranslationLanguage(source) || !isTranslationLanguage(target)) {
    translationBusy = false
    updateTranslateButton()
    setStatus(t(locale, 'translationUnsupportedSource'), true)
    return
  }
  if (source === target) {
    translationBusy = false
    updateTranslateButton()
    setStatus(t(locale, 'translationSameLanguage'), true)
    return
  }
  setTranslationResult('')
  setStatus(t(locale, translationModelReady ? 'translationWorking' : 'translationLoading'))
  try {
    const translated = await translateFullText(text, source, target, (progress) =>
      showTranslationProgress(progress)
    )
    if (runId !== translationRunId || !translateEnabled) return
    translationModelReady = true
    hideTranslationProgress()
    refreshTranslationStatus()
    setTranslationResult(translated)
    setStatus(t(locale, 'ready'))
  } catch (e) {
    if (runId !== translationRunId || !translateEnabled) return
    translationModelReady = false
    hideTranslationProgress()
    refreshTranslationStatus()
    setStatus(String(e), true)
  } finally {
    if (runId === translationRunId) {
      translationBusy = false
      updateTranslateButton()
    }
  }
}

async function setTranslateEnabled(on: boolean) {
  translateEnabled = on
  config.translate_enabled = on
  updateTranslateButton()
  void saveConfig({ translate_enabled: on })
  if (!on) {
    translationRunId++
    translationBusy = false
    translationSourceBuffer = ''
    hideTranslationProgress()
    updateTranslateButton()
    await closeTranslationSplit()
    setStatus(t(getLocale(), 'ready'))
    return
  }
  await openTranslationSplit()
  if (resultHasTranscript()) {
    await translateCurrentText()
  }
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
  deleteRecordingAfter = false,
  flushTranslation = true
): Promise<string> {
  setStatus(t(getLocale(), 'transcribing'))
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
    if (!(await ensureWhisperReady())) return ''
    if (!assertTranslationReady()) return ''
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
    let insertText = text.trim()
    let translatedChunk: string | undefined
    if (translationActive()) {
      const translated = await applyTranslationIfNeeded(text, flushTranslation)
      if (translated) {
        translatedChunk = translated
        if (resultDisplayMode === 'protocol') setResultDisplayMode('last')
        await openTranslationSplit()
        insertText = translated
      } else if (translationSourceBuffer) {
        await openTranslationSplit()
        setStatus(t(getLocale(), 'translationPending'))
        return ''
      }
    }
    if (!append) {
      translationSourceBuffer = ''
    }
    appendProtocolSegment(text, translatedChunk)
    showLastTranscription(text, translatedChunk)
    setStatus(t(getLocale(), append ? 'segmentDone' : 'done'))
    if (config.direct_insert && insertText) {
      try {
        await writeText(insertText)
        await invoke('inject_text', { text: insertText })
        setStatus(t(getLocale(), append ? 'segmentInserted' : 'inserted'))
      } catch (e) {
        setStatus(t(getLocale(), 'insertFailed').replace('{error}', String(e)), true)
      }
    }
    return insertText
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
    translationSourceBuffer = ''
    recordBtn.classList.add('recording')
    recordBtn.textContent = t(getLocale(), 'stop')
    const mode = config.recording_mode || 'toggle'
    if (mode === 'continuous') {
      lastSegmentOriginal = ''
      lastSegmentTranslation = ''
      if (resultDisplayMode === 'protocol') renderProtocolView()
      else {
        setResult('')
        clearTranslationResult()
      }
      setStatus(t(getLocale(), 'continuousRecording'))
      continuousIntervalId = setInterval(async () => {
        if (!isRecording || continuousSegmentBusy || stopRecordingInFlight) return
        continuousSegmentBusy = true
        try {
          const path = await stopRecordingSafe()
          if (path) await doTranscribe(path, true, true, false)
          if (!isRecording) return
          await startRecording()
          setStatus(t(getLocale(), 'continuousRecording'))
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
      setStatus(t(getLocale(), 'recording'))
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
  setStatus(t(getLocale(), 'stopping'))
  try {
    await waitForContinuousSegmentIdle()
    const path = await stopRecordingSafe()
    if (path) {
      await doTranscribe(path, true, true, true)
    } else if (translationActive() && translationSourceBuffer) {
      const flushed = await applyTranslationIfNeeded('', true)
      if (flushed) {
        appendProtocolTranslationTail(flushed)
        lastSegmentTranslation = lastSegmentTranslation
          ? `${lastSegmentTranslation} ${flushed}`.trim()
          : flushed.trim()
        syncProtocolSaveButton()
        if (resultDisplayMode === 'protocol') {
          renderProtocolView()
        } else {
          await openTranslationSplit()
          setTranslationResult(lastSegmentTranslation)
        }
        if (config.direct_insert) {
          await writeText(flushed)
          await invoke('inject_text', { text: flushed })
        }
      }
      setStatus(t(getLocale(), 'done'))
    } else {
      setStatus(t(getLocale(), 'noRecording'), true)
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
    translationSourceBuffer = ''
    clearTranslationResult()
    await doTranscribe(selected, false, false, true)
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
    whisperStatusEl.textContent = `✗ ${t(getLocale(), 'statusLoadFailed')}`
    whisperStatusEl.className = 'whisper-status err'
    updateWhisperButtons()
  }
}

let whisperManageRunning = false
let setupRunning = false

async function runWhisperManage(action: 'install' | 'change_model' | 'uninstall') {
  if (whisperManageRunning) return
  whisperManageRunning = true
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
      whisperStatusEl.textContent = t(getLocale(), manageAction === 'install' ? 'installing' : 'changingModel')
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
      local_model_id: config.local_model_id,
      setup_complete: config.setup_complete
    })
    updateWhisperButtons()
  } catch (e) {
    whisperStatusEl.textContent = `✗ ${String(e)}`
    whisperStatusEl.className = 'whisper-status err'
  } finally {
    whisperManageRunning = false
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
  if (setupRunning) return
  setupRunning = true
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
    setupRunning = false
    hideDownloadProgress('setup')
    setupContinueBtn.disabled = false
  }
}

setupContinueBtn.addEventListener('click', () => {
  void completeSetup()
})

async function injectPlainText(text: string, okStatus: string) {
  try {
    await writeText(text)
    await invoke('inject_text', { text })
    setStatus(okStatus)
  } catch (e) {
    setStatus(String(e), true)
  }
}

injectBtn.addEventListener('click', async () => {
  const text = injectableMainText()
  if (!text) return
  await injectPlainText(text, t(getLocale(), 'textInserted'))
})

injectTranslationBtn.addEventListener('click', async () => {
  const text = getTranslationText()
  if (!text) return
  await injectPlainText(text, t(getLocale(), 'injectTranslation'))
})

viewLastBtn.addEventListener('click', () => setResultDisplayMode('last'))
viewProtocolBtn.addEventListener('click', () => setResultDisplayMode('protocol'))
saveProtocolBtn.addEventListener('click', () => {
  void (async () => {
    const locale = getLocale()
    if (await saveProtocolToFile(locale)) {
      setStatus(t(locale, 'protocolSaved'))
    }
  })()
})

translateBtn.addEventListener('click', () => {
  void setTranslateEnabled(!translateEnabled)
})

translationCloseBtn.addEventListener('click', () => {
  void setTranslateEnabled(false)
})

translateSourceInput.addEventListener('change', () => {
  if (translateEnabled && resultHasTranscript() && !translationBusy) {
    void translateCurrentText()
  }
})

translateTargetInput.addEventListener('change', () => {
  if (translateEnabled && resultHasTranscript() && !translationBusy) {
    void translateCurrentText()
  }
})

themeBtn.addEventListener('click', cycleTheme)

function closeSettingsPanel() {
  if (settingsPanel.classList.contains('hidden')) return
  if (hotkeyDetectActive) stopHotkeyDetect(false)
  settingsPanel.classList.add('hidden')
  applyAndSaveSettings().catch((e) => console.warn('Settings save:', e))
}

settingsBtn.addEventListener('click', () => {
  const opening = settingsPanel.classList.contains('hidden')
  settingsPanel.classList.toggle('hidden')
  if (opening && transcriptionModeSelect.value === 'local') {
    void refreshSystemCheck(settingsSystemCheckEl)
  }
})

settingsCloseBtn.addEventListener('click', () => {
  closeSettingsPanel()
})

document.addEventListener('pointerdown', (event) => {
  if (settingsPanel.classList.contains('hidden')) return
  const target = event.target
  if (!(target instanceof Node)) return
  if (settingsPanel.contains(target) || settingsBtn.contains(target)) return
  closeSettingsPanel()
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
  const themeTitle = t(getLocale(), isDark ? 'themeToLight' : 'themeToDark')
  themeBtn.title = themeTitle
  themeBtn.setAttribute('aria-label', themeTitle)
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
    output_language: outputLanguageInput.value.trim(),
    hotkey: readHotkeyFromInputs() || defaults.hotkey,
    transcription_mode: transcriptionModeSelect.value,
    recording_mode: recordingModeSelect.value,
    whisper_path: config.whisper_path,
    whisper_model: config.whisper_model,
    direct_insert: directInsertCheckbox.checked,
    translate_enabled: translateEnabled,
    theme,
    locale: isLocale(locale) ? locale : 'de'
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
      setStatus(t(getLocale(), 'hotkeyStatus').replace('{hotkey}', currentHotkey))
    } catch (e) {
      setStatus(t(getLocale(), 'hotkeyError').replace('{error}', String(e)), true)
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
for (const el of [languageInput, outputLanguageInput, transcriptionModeSelect, recordingModeSelect, directInsertCheckbox]) {
  el.addEventListener('change', () => applyAndSaveSettings())
}
translationInstallBtn.addEventListener('click', () => {
  void loadTranslationModel()
})
translationReloadBtn.addEventListener('click', () => {
  void reloadTranslationModel()
})
async function requestQuitApp(): Promise<void> {
  if (!isTauri()) {
    window.close()
    return
  }
  const locale = getLocale()
  const outcome = await promptSaveProtocolOnQuit(locale)
  if (outcome === 'cancelled') return
  if (outcome === 'saved') setStatus(t(locale, 'protocolSaved'))
  await invoke('quit_app')
}

quitAppBtn.addEventListener('click', () => {
  void requestQuitApp()
})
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
  listen('quassel://request-quit', () => {
    void requestQuitApp()
  }).catch(() => {})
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
  populateOutputLanguageSelect()
  outputLanguageInput.value = config.output_language
  populateTranslateLanguageSelects()
  refreshTranslationStatus()
  setTranslationResult('')
  translateEnabled = !!config.translate_enabled
  updateTranslateButton()
  if (translateEnabled) {
    void openTranslationSplit()
  }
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
  setResultDisplayMode('last')
  syncProtocolSaveButton()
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
      setStatus(t(getLocale(), 'hotkeyReady').replace('{hotkey}', config.hotkey))
    } catch (e) {
      console.warn('Hotkey:', e)
      setStatus(t(getLocale(), 'hotkeyNotRegistered'))
    }
  } else {
    setStatus(t(getLocale(), 'ready'))
  }
}

document.addEventListener('DOMContentLoaded', () => {
  setTimeout(init, 200)
})
