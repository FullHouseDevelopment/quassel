import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  Catalog,
  HardwareProfile,
  ProgressEvent,
  Recommendations,
  TranscribeOptions,
} from './types'

const PLUGIN = 'plugin:local-transcribe'
const PROGRESS = 'local-transcribe://progress'

export class LocalTranscribe {
  private constructor() {}

  static connect(): LocalTranscribe {
    return new LocalTranscribe()
  }

  async catalog(): Promise<Catalog> {
    return invoke<Catalog>(`${PLUGIN}|catalog`)
  }

  async hardwareProfile(): Promise<HardwareProfile> {
    return invoke<HardwareProfile>(`${PLUGIN}|hardware_profile`)
  }

  async recommend(): Promise<Recommendations> {
    return invoke<Recommendations>(`${PLUGIN}|recommend`)
  }

  async ffmpegStatus(): Promise<{
    installed: boolean
    bundled: boolean
    path?: string
    installDir?: string
  }> {
    return invoke(`${PLUGIN}|ffmpeg_status`)
  }

  async status(engineId: string, configuredPath?: string): Promise<Record<string, unknown>> {
    return invoke(`${PLUGIN}|status`, {
      engineId,
      configuredPath: configuredPath ?? null,
    })
  }

  async install(engineId: string, modelId: string): Promise<Record<string, unknown>> {
    return invoke(`${PLUGIN}|install`, { engineId, modelId })
  }

  async updateRuntime(engineId: string): Promise<Record<string, unknown>> {
    return invoke(`${PLUGIN}|update_runtime`, { engineId })
  }

  async checkRuntimeUpdates(engineId: string): Promise<Record<string, unknown>> {
    return invoke(`${PLUGIN}|check_runtime_updates`, { engineId })
  }

  async manage(
    engineId: string,
    action: string,
    modelFilename?: string | null,
    configuredPath?: string | null
  ): Promise<Record<string, unknown>> {
    return invoke(`${PLUGIN}|manage`, {
      engineId,
      action,
      modelFilename: modelFilename ?? null,
      configuredPath: configuredPath ?? null,
    })
  }

  async transcribe(wavPath: string, options: TranscribeOptions): Promise<string> {
    return invoke<string>(`${PLUGIN}|transcribe`, {
      engineId: options.engineId,
      wavPath,
      modelId: options.modelId,
      language: options.language ?? null,
      configuredPath: options.configuredPath ?? null,
    })
  }

  onProgress(handler: (event: ProgressEvent) => void): Promise<UnlistenFn> {
    return listen<ProgressEvent>(PROGRESS, (e) => handler(e.payload))
  }
}