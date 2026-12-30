export type ProtocolSegment = {
  original: string
  translation?: string
  at: number
}

const segments: ProtocolSegment[] = []

export function clearProtocol(): void {
  segments.length = 0
}

export function appendProtocolSegment(original: string, translation?: string): void {
  const o = original.trim()
  if (!o) return
  const tr = translation?.trim()
  segments.push({
    original: o,
    translation: tr || undefined,
    at: Date.now()
  })
}

export function protocolHasContent(): boolean {
  return segments.length > 0
}

export function formatProtocolText(includeTranslations: boolean): string {
  return segments
    .map((s) => {
      if (!s.original.trim()) {
        return includeTranslations && s.translation ? s.translation : ''
      }
      if (includeTranslations && s.translation) {
        return `${s.original}\n\n${s.translation}`
      }
      return s.original
    })
    .filter(Boolean)
    .join('\n\n')
}

export function appendProtocolTranslationTail(translation: string): void {
  const tr = translation.trim()
  if (!tr) return
  const last = segments[segments.length - 1]
  if (last) {
    last.translation = last.translation ? `${last.translation} ${tr}`.trim() : tr
    return
  }
  segments.push({ original: '', translation: tr, at: Date.now() })
}