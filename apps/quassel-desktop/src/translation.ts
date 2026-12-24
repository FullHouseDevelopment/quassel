/**
 * Satzweise Übersetzung nach der Transkription.
 * Whisper liefert den Quelltext; M2M100 übersetzt nur fertige Sätze.
 */

export interface TranslationLanguage {
  code: string
  nameDe: string
  nameEn: string
  /** FLEURS-Fehlerrate Whisper medium, WER bzw. CER */
  inputErrorMedium: number
  inputMetric: 'WER' | 'CER'
}

/**
 * Schnittmenge aus brauchbarer Whisper-medium-Erkennung und etablierten
 * M2M100-Zielsprachen. Hindi, Bengalisch und ähnlich schwache ASR-Sprachen
 * bleiben draußen.
 */
export const TRANSLATION_LANGUAGES: TranslationLanguage[] = [
  { code: 'de', nameDe: 'Deutsch', nameEn: 'German', inputErrorMedium: 6.5, inputMetric: 'WER' },
  { code: 'en', nameDe: 'Englisch', nameEn: 'English', inputErrorMedium: 4.4, inputMetric: 'WER' },
  { code: 'zh', nameDe: 'Chinesisch', nameEn: 'Chinese', inputErrorMedium: 12.1, inputMetric: 'CER' },
  { code: 'es', nameDe: 'Spanisch', nameEn: 'Spanish', inputErrorMedium: 3.6, inputMetric: 'WER' },
  { code: 'fr', nameDe: 'Französisch', nameEn: 'French', inputErrorMedium: 8.7, inputMetric: 'WER' },
  { code: 'it', nameDe: 'Italienisch', nameEn: 'Italian', inputErrorMedium: 5.2, inputMetric: 'WER' },
  { code: 'pt', nameDe: 'Portugiesisch', nameEn: 'Portuguese', inputErrorMedium: 5.0, inputMetric: 'WER' },
  { code: 'nl', nameDe: 'Niederländisch', nameEn: 'Dutch', inputErrorMedium: 9.9, inputMetric: 'WER' },
  { code: 'pl', nameDe: 'Polnisch', nameEn: 'Polish', inputErrorMedium: 8.0, inputMetric: 'WER' },
  { code: 'ru', nameDe: 'Russisch', nameEn: 'Russian', inputErrorMedium: 7.2, inputMetric: 'WER' },
  { code: 'ja', nameDe: 'Japanisch', nameEn: 'Japanese', inputErrorMedium: 7.1, inputMetric: 'CER' },
  { code: 'ko', nameDe: 'Koreanisch', nameEn: 'Korean', inputErrorMedium: 16.4, inputMetric: 'WER' },
  { code: 'tr', nameDe: 'Türkisch', nameEn: 'Turkish', inputErrorMedium: 10.4, inputMetric: 'WER' },
  { code: 'id', nameDe: 'Indonesisch', nameEn: 'Indonesian', inputErrorMedium: 10.2, inputMetric: 'WER' },
  { code: 'vi', nameDe: 'Vietnamesisch', nameEn: 'Vietnamese', inputErrorMedium: 12.7, inputMetric: 'WER' }
]

export const TRANSLATION_MODEL_ID = 'Xenova/m2m100_418M'

const LANGUAGE_CODES = new Set(TRANSLATION_LANGUAGES.map((l) => l.code))

export function isTranslationLanguage(code: string): boolean {
  return LANGUAGE_CODES.has(code)
}

/** Gesprochene Sprache für M2M100. Auto-Werte sind keine gültige Quelle. */
export function resolveTranslationSource(language: string, engineId: string): string | null {
  const raw = language.trim().toLowerCase()
  if (engineId === 'sherpa') {
    if (!raw || raw === 'en') return 'en'
    return null
  }
  if (!raw || raw === 'auto' || raw.startsWith('auto:')) return null
  return isTranslationLanguage(raw) ? raw : null
}

export function translationNeeded(source: string | null, target: string): boolean {
  const tgt = target.trim().toLowerCase()
  if (!tgt) return false
  if (!isTranslationLanguage(tgt)) return false
  return source !== tgt
}

/** Grobe Schrifterkennung, wenn die Transkriptionssprache auf Auto steht. */
export function detectTranslationLanguage(text: string): string | null {
  let han = 0
  let hira = 0
  let kata = 0
  let hangul = 0
  let cyrillic = 0
  for (const ch of text.slice(0, 800)) {
    const c = ch.codePointAt(0) ?? 0
    if (c >= 0x3040 && c <= 0x309f) hira++
    else if (c >= 0x30a0 && c <= 0x30ff) kata++
    else if (c >= 0xac00 && c <= 0xd7af) hangul++
    else if (c >= 0x4e00 && c <= 0x9fff) han++
    else if (c >= 0x0400 && c <= 0x04ff) cyrillic++
  }
  if (hira + kata >= 4) return 'ja'
  if (hangul >= 4) return 'ko'
  if (han >= 4) return 'zh'
  if (cyrillic >= 4) return 'ru'
  return null
}

function isDigit(ch: string | undefined): boolean {
  return !!ch && ch >= '0' && ch <= '9'
}

function isSentencePunctuation(ch: string): boolean {
  return ch === '.' || ch === '!' || ch === '?' || ch === '。' || ch === '！' || ch === '？' || ch === '…'
}

/**
 * Trennt fertige Sätze vom Rest. Der Rest bleibt im Puffer, bis ein Satzende
 * da ist oder `flush` den letzten Satz freigibt.
 */
export function takeCompleteSentences(
  text: string,
  flush: boolean
): { complete: string[]; rest: string } {
  const complete: string[] = []
  let start = 0
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    if (!isSentencePunctuation(ch)) continue
    if (ch === '.' && isDigit(text[i - 1]) && isDigit(text[i + 1])) continue

    let end = i + 1
    while (end < text.length && isSentencePunctuation(text[end])) end++
    while (end < text.length && /["'»”)\]]/.test(text[end])) end++

    const atEnd = end >= text.length
    const followedBySpace = !atEnd && /\s/.test(text[end])
    const cjkEnd = ch === '。' || ch === '！' || ch === '？'
    if (!atEnd && !followedBySpace && !cjkEnd) continue

    const sentence = text.slice(start, end).trim()
    if (sentence) complete.push(sentence)
    start = end
    i = end - 1
  }
  const rest = text.slice(start).trim()
  if (flush && rest) {
    complete.push(rest)
    return { complete, rest: '' }
  }
  return { complete, rest }
}

type Translator = (
  text: string,
  options: { src_lang: string; tgt_lang: string }
) => Promise<Array<{ translation_text: string }>>

let cachedTranslator: Translator | null = null
/** Seriell: nie zwei Pipeline-Loads parallel (sonst RAM-Spike / System-Freeze). */
let loadMutex: Promise<void> = Promise.resolve()
let loadEpoch = 0

export const TRANSLATION_LOAD_CANCELLED = 'translation_load_cancelled'

function enqueueTranslationLoad<T>(work: () => Promise<T>): Promise<T> {
  const run = loadMutex.then(work, work)
  loadMutex = run.then(
    () => undefined,
    () => undefined
  )
  return run
}

async function configureTranslationRuntime(): Promise<void> {
  const { env } = await import('@huggingface/transformers')
  const cores = typeof navigator !== 'undefined' ? navigator.hardwareConcurrency || 4 : 4
  const onnx = env.backends.onnx as { wasm?: { numThreads?: number; simd?: boolean } }
  onnx.wasm = {
    ...onnx.wasm,
    // Weniger Threads beim Laden/Inferenz → weniger „ganzer PC hängt“.
    numThreads: Math.max(1, Math.min(2, Math.floor(cores / 2))),
    simd: true
  }
  env.useBrowserCache = true
}

/** Verwirft die gecachte Pipeline-Instanz (nächstes Laden wartet auf laufende Queue). */
export function resetTranslator(): void {
  loadEpoch++
  cachedTranslator = null
}

export function isTranslationLoadCancelled(err: unknown): boolean {
  return err instanceof Error && err.message === TRANSLATION_LOAD_CANCELLED
}

export type TranslationProgress = {
  percent: number | null
  loaded?: number
  total?: number
  stage?: string
}

async function loadTranslatorPipeline(
  epoch: number,
  onProgress?: (progress: TranslationProgress) => void
): Promise<Translator> {
  await configureTranslationRuntime()
  const { pipeline } = await import('@huggingface/transformers')
  if (epoch !== loadEpoch) {
    throw new Error(TRANSLATION_LOAD_CANCELLED)
  }
  const translator = await pipeline('translation', TRANSLATION_MODEL_ID, {
    dtype: 'q8',
    progress_callback: (item: { status?: string; progress?: number; loaded?: number; total?: number }) => {
      if (!onProgress) return
      const percent = typeof item.progress === 'number' ? item.progress : null
      onProgress({
        percent,
        loaded: item.loaded,
        total: item.total,
        stage: item.status === 'progress' || item.status === 'download' ? 'download' : item.status
      })
    }
  })
  if (epoch !== loadEpoch) {
    throw new Error(TRANSLATION_LOAD_CANCELLED)
  }
  return translator as unknown as Translator
}

export async function ensureTranslator(
  onProgress?: (progress: TranslationProgress) => void
): Promise<Translator> {
  if (cachedTranslator) return cachedTranslator
  return enqueueTranslationLoad(async () => {
    if (cachedTranslator) return cachedTranslator
    const epoch = loadEpoch
    const translator = await loadTranslatorPipeline(epoch, onProgress)
    cachedTranslator = translator
    return translator
  })
}

/** Einmal entladen und seriell neu laden – kein paralleler zweiter Download. */
export async function reloadTranslator(
  onProgress?: (progress: TranslationProgress) => void
): Promise<Translator> {
  resetTranslator()
  return enqueueTranslationLoad(async () => {
    if (cachedTranslator) return cachedTranslator
    const epoch = loadEpoch
    const translator = await loadTranslatorPipeline(epoch, onProgress)
    cachedTranslator = translator
    return translator
  })
}

export async function translateSentences(
  sentences: string[],
  source: string,
  target: string,
  onProgress?: (progress: TranslationProgress) => void
): Promise<string[]> {
  if (!sentences.length) return []
  if (source === target) return sentences
  const translator = await ensureTranslator(onProgress)
  const out: string[] = []
  for (const sentence of sentences) {
    const result = await translator(sentence, { src_lang: source, tgt_lang: target })
    const translated = result[0]?.translation_text?.trim()
    out.push(translated || sentence)
  }
  return out
}

export async function translateCompletedText(
  bufferedSource: string,
  flush: boolean,
  source: string,
  target: string,
  onProgress?: (progress: TranslationProgress) => void
): Promise<{ translated: string; rest: string }> {
  const { complete, rest } = takeCompleteSentences(bufferedSource, flush)
  const translatedParts = await translateSentences(complete, source, target, onProgress)
  return { translated: translatedParts.join(' ').trim(), rest }
}

/** Übersetzt den gesamten Textfeld-Inhalt, inklusive letztem Satz ohne Punkt. */
export async function translateFullText(
  text: string,
  source: string,
  target: string,
  onProgress?: (progress: TranslationProgress) => void
): Promise<string> {
  const { translated } = await translateCompletedText(text, true, source, target, onProgress)
  return translated
}
