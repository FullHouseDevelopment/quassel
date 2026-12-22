export interface ProgressEvent {
  stage: string
  loaded: number
  total?: number | null
  percent?: number | null
}

export interface CatalogEngine {
  id: string
  name: string
  license?: string
  homepage?: string
}

export interface CatalogModel {
  id: string
  engine_id: string
  display_name: string
  size_mb?: number
  languages?: string[]
  quality_tier?: string
  speed_tier?: string
  download_filename?: string
}

export interface Catalog {
  engines: CatalogEngine[]
  models: CatalogModel[]
}

export interface HardwareProfile {
  ram_gb: number
  cpu_logical: number
  os: string
  arch: string
  gpu_hint?: string
}

export interface Recommendation {
  engine_id: string
  model_id: string
  reason: string
}

export interface Recommendations {
  primary: Recommendation
  alternatives: Recommendation[]
}

export interface TranscribeOptions {
  engineId: string
  modelId: string
  language?: string
  configuredPath?: string
}