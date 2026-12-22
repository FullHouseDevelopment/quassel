import { LocalTranscribe } from 'local-transcribe'
import { parseModelSelectValue } from 'local-transcribe/ui'

export const lt = LocalTranscribe.connect()

export interface LocalSelection {
  local_engine_id: string
  local_model_id: string
  /** Legacy whisper folder override */
  whisper_path: string
}

export async function migrateLocalConfig(cfg: {
  whisper_path: string
  whisper_model: string
  local_engine_id?: string
  local_model_id?: string
}): Promise<LocalSelection> {
  let engine = cfg.local_engine_id || 'whisper'
  let model = cfg.local_model_id || cfg.whisper_model || 'ggml-base'
  if (!cfg.local_model_id && cfg.whisper_model) {
    model = cfg.whisper_model.replace(/\.bin$/, '')
    if (!model.startsWith('ggml-')) model = `ggml-${model}`
  }
  if (!cfg.local_engine_id && (cfg.whisper_path || cfg.whisper_model)) {
    engine = 'whisper'
  }
  return {
    local_engine_id: engine,
    local_model_id: model,
    whisper_path: cfg.whisper_path,
  }
}

export async function installLocalModel(engineId: string, modelId: string): Promise<void> {
  await lt.install(engineId, modelId)
}

export async function manageLocal(
  action: string,
  selection: LocalSelection,
  modelFilename?: string
): Promise<Record<string, unknown>> {
  return lt.manage(
    selection.local_engine_id,
    action,
    modelFilename ?? null,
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
  let model = cfg.local_model_id || cfg.whisper_model || 'ggml-base.bin'
  if (!model.endsWith('.bin') && engine === 'whisper') model = `${model}.bin`
  return {
    local_engine_id: engine,
    local_model_id: model,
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
    modelId: selection.local_model_id,
    language,
    configuredPath: selection.whisper_path || undefined,
  })
}

export function modelIdFromSelectValue(value: string): { engineId: string; modelId: string } {
  if (value.includes('::')) return parseModelSelectValue(value)
  return { engineId: 'whisper', modelId: value.replace(/\.bin$/, '') }
}