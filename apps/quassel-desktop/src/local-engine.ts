import { LocalTranscribe } from 'local-transcribe'
import { parseModelSelectValue as parseModelSelectValueUi } from 'local-transcribe/ui'

export const lt = LocalTranscribe.connect()

/** v0.3.2: `%LOCALAPPDATA%/com.quassel.app/whisper` — ab 0.3.3 unter `local-transcribe/whisper`. */
export function normalizeLegacyWhisperPath(whisperPath: string): string {
  const trimmed = whisperPath.trim()
  if (!trimmed) return ''
  const norm = trimmed.replace(/\\/g, '/').toLowerCase()
  if (/\/com\.quassel\.app\/whisper\/?$/.test(norm)) return ''
  return trimmed
}

export interface LocalSelection {
  local_engine_id: string
  local_model_id: string
  /** Legacy whisper folder override */
  whisper_path: string
}

/** Catalog model id per engine (Whisper: *.bin, Sherpa: kein .bin-Suffix). */
export function normalizeLocalModelId(engineId: string, raw: string): string {
  const id = (raw || '').trim()
  if (engineId === 'sherpa') {
    return id.replace(/\.bin$/i, '')
  }
  let stem = id.replace(/\.bin$/i, '')
  if (!stem) stem = 'ggml-base'
  if (!stem.startsWith('ggml-')) stem = `ggml-${stem}`
  return stem.endsWith('.bin') ? stem : `${stem}.bin`
}

export function displayModelName(engineId: string, modelId: string): string {
  const norm = normalizeLocalModelId(engineId, modelId)
  return engineId === 'whisper' ? norm.replace(/\.bin$/i, '') : norm
}

export async function migrateLocalConfig(cfg: {
  whisper_path: string
  whisper_model: string
  local_engine_id?: string
  local_model_id?: string
}): Promise<LocalSelection> {
  let engine = cfg.local_engine_id || 'whisper'
  if (!cfg.local_engine_id && (cfg.whisper_path || cfg.whisper_model)) {
    engine = 'whisper'
  }
  const raw =
    cfg.local_model_id ||
    (cfg.whisper_model ? cfg.whisper_model : engine === 'whisper' ? 'ggml-base' : 'parakeet-tdt-0.6b-en-int8')
  const model = normalizeLocalModelId(engine, raw)
  const whisper_path = normalizeLegacyWhisperPath(cfg.whisper_path)
  return {
    local_engine_id: engine,
    local_model_id: model,
    whisper_path,
  }
}

export async function installLocalModel(engineId: string, modelId: string): Promise<void> {
  await lt.install(engineId, normalizeLocalModelId(engineId, modelId))
}

export async function manageLocal(
  action: string,
  selection: LocalSelection,
  modelFilename?: string
): Promise<Record<string, unknown>> {
  const model =
    modelFilename != null
      ? normalizeLocalModelId(selection.local_engine_id, modelFilename)
      : null
  return lt.manage(
    selection.local_engine_id,
    action,
    model,
    selection.whisper_path || null
  )
}

export function localSelectionFromConfig(cfg: {
  whisper_path: string
  whisper_model: string
  local_engine_id?: string
  local_model_id?: string
}): LocalSelection {
  const engine = cfg.local_engine_id || 'whisper'
  const raw = cfg.local_model_id || cfg.whisper_model || 'ggml-base.bin'
  return {
    local_engine_id: engine,
    local_model_id: normalizeLocalModelId(engine, raw),
    whisper_path: cfg.whisper_path,
  }
}

export async function transcribeWithLocal(
  wavPath: string,
  selection: LocalSelection,
  language?: string
): Promise<string> {
  return lt.transcribe(wavPath, {
    engineId: selection.local_engine_id,
    modelId: normalizeLocalModelId(selection.local_engine_id, selection.local_model_id),
    language,
    configuredPath: selection.whisper_path || undefined,
  })
}

export function modelIdFromSelectValue(value: string): { engineId: string; modelId: string } {
  if (value.includes('::')) {
    const parsed = parseModelSelectValueUi(value)
    return {
      engineId: parsed.engineId,
      modelId: normalizeLocalModelId(parsed.engineId, parsed.modelId),
    }
  }
  return { engineId: 'whisper', modelId: normalizeLocalModelId('whisper', value) }
}