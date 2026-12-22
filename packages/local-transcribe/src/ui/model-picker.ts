import type { Catalog, Recommendation } from '../types'

/** Fill a &lt;select&gt; from catalog models (optional engine filter). */
export function populateModelSelect(
  select: HTMLSelectElement,
  catalog: Catalog,
  engineId?: string
): void {
  select.replaceChildren()
  const models = engineId
    ? catalog.models.filter((m) => m.engine_id === engineId)
    : catalog.models
  for (const m of models) {
    const opt = document.createElement('option')
    opt.value = `${m.engine_id}::${m.id}`
    opt.textContent = m.display_name
    opt.dataset.engineId = m.engine_id
    opt.dataset.modelId = m.id
    select.appendChild(opt)
  }
}

export function applyRecommendedOption(
  select: HTMLSelectElement,
  recommendation: Recommendation
): void {
  const want = `${recommendation.engine_id}::${recommendation.model_id}`
  for (const opt of Array.from(select.options)) {
    if (opt.value === want) {
      select.value = want
      return
    }
  }
}

export function parseModelSelectValue(value: string): { engineId: string; modelId: string } {
  const [engineId, modelId] = value.split('::')
  return { engineId, modelId }
}