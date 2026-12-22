import type { Catalog, CatalogModel, Recommendation } from '../types'

export function modelSelectValue(engineId: string, modelId: string): string {
  return `${engineId}::${modelId}`
}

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
    opt.value = modelSelectValue(m.engine_id, m.id)
    opt.textContent = formatModelOptionLabel(m)
    opt.dataset.engineId = m.engine_id
    opt.dataset.modelId = m.id
    select.appendChild(opt)
  }
}

export function formatModelOptionLabel(m: CatalogModel): string {
  const langs =
    m.languages?.length && !m.languages.includes('multilingual')
      ? `, ${m.languages.join('/')}`
      : ''
  if (m.size_mb != null && m.size_mb > 0) {
    return `${m.display_name}${langs} (~${m.size_mb} MB)`
  }
  return `${m.display_name}${langs}`
}

export function applyRecommendedOption(
  select: HTMLSelectElement,
  recommendation: Recommendation
): void {
  const want = modelSelectValue(recommendation.engine_id, recommendation.model_id)
  for (const opt of Array.from(select.options)) {
    if (opt.value === want) {
      select.value = want
      return
    }
  }
}

export function applyConfigToModelSelect(
  select: HTMLSelectElement,
  engineId: string,
  modelId: string
): void {
  const want = modelSelectValue(engineId, modelId)
  if (Array.from(select.options).some((o) => o.value === want)) {
    select.value = want
    return
  }
  const legacy = modelId.endsWith('.bin') ? modelId : `${modelId}.bin`
  for (const opt of Array.from(select.options)) {
    if (opt.value.endsWith(`::${legacy}`) || opt.dataset.modelId === modelId) {
      select.value = opt.value
      return
    }
  }
}

export function parseModelSelectValue(value: string): { engineId: string; modelId: string } {
  const sep = value.indexOf('::')
  if (sep === -1) {
    return { engineId: 'whisper', modelId: value }
  }
  return {
    engineId: value.slice(0, sep),
    modelId: value.slice(sep + 2),
  }
}

function tierMarks(tier: number | undefined, max: number, symbol: string): string {
  const n = Math.max(0, Math.min(max, tier ?? 0))
  return symbol.repeat(n) + (n < max ? '·'.repeat(max - n) : '')
}

export function renderModelCompareTable(
  tbody: HTMLTableSectionElement,
  catalog: Catalog
): void {
  tbody.replaceChildren()
  const engines = new Map(catalog.engines.map((e) => [e.id, e.name]))
  const sorted = [...catalog.models].sort((a, b) => {
    const eq = a.engine_id.localeCompare(b.engine_id)
    if (eq !== 0) return eq
    return (b.quality_tier ?? 0) - (a.quality_tier ?? 0)
  })
  for (const m of sorted) {
    const tr = document.createElement('tr')
    const engineName = engines.get(m.engine_id) ?? m.engine_id
    const size =
      m.size_mb != null && m.size_mb > 0 ? `~${m.size_mb} MB` : '—'
    tr.innerHTML = `<td>${escapeHtml(m.display_name)}<br><small>${escapeHtml(engineName)}</small></td>
      <td>${tierMarks(m.speed_tier, 5, '⚡')}</td>
      <td>${tierMarks(m.quality_tier, 5, '★')}</td>
      <td>${size}</td>`
    tbody.appendChild(tr)
  }
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}