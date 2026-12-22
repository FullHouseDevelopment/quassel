import type { LocalTranscribe } from '../client'
import type { ProgressEvent } from '../types'

export function wireSetupProgress(
  lt: LocalTranscribe,
  elements: {
    box: HTMLElement
    fill: HTMLElement
    text: HTMLElement
  }
): () => void {
  let unlisten: (() => void) | undefined
  lt.onProgress((p: ProgressEvent) => {
    elements.box.classList.remove('hidden')
    const total = p.total ?? 0
    const loaded = p.loaded ?? 0
    const percent =
      p.percent ??
      (total > 0 ? Math.min(100, Math.round((loaded / total) * 100)) : null)
    if (percent != null) elements.fill.style.width = `${percent}%`
    elements.text.textContent = p.stage
  }).then((fn) => {
    unlisten = fn
  })
  return () => {
    unlisten?.()
    elements.box.classList.add('hidden')
    elements.fill.style.width = '0%'
    elements.text.textContent = ''
  }
}