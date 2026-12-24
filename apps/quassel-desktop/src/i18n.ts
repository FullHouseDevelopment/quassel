/** UI-Übersetzungen – zentrale Stelle für alle sprachabhängigen Texte */
import { TRANSLATION_LANGUAGES } from './translation'
import de from './locales/de'
import en from './locales/en'
import zh from './locales/zh'
import es from './locales/es'
import fr from './locales/fr'
import it from './locales/it'
import pt from './locales/pt'
import nl from './locales/nl'
import pl from './locales/pl'
import ru from './locales/ru'
import ja from './locales/ja'
import ko from './locales/ko'
import tr from './locales/tr'
import id from './locales/id'
import vi from './locales/vi'

export type Locale = (typeof TRANSLATION_LANGUAGES)[number]['code']
export type MessageKey = keyof typeof de

export const LOCALES: Locale[] = TRANSLATION_LANGUAGES.map((lang) => lang.code)

export const strings: Record<Locale, Record<MessageKey, string>> = {
  de,
  en,
  zh,
  es,
  fr,
  it,
  pt,
  nl,
  pl,
  ru,
  ja,
  ko,
  tr,
  id,
  vi
}

export function isLocale(value: string): value is Locale {
  return (LOCALES as string[]).includes(value)
}

export function t(locale: Locale, key: string): string {
  const typed = key as MessageKey
  return strings[locale]?.[typed] ?? strings.de[typed] ?? key
}

export function isKnownMessage(text: string | null | undefined, key: MessageKey): boolean {
  const value = (text ?? '').trim()
  if (!value) return false
  return LOCALES.some((locale) => strings[locale][key] === value)
}

/** Sprachnamen in der aktuellen UI-Sprache. */
export function languageLabel(code: string, locale: Locale): string {
  try {
    const name = new Intl.DisplayNames([locale], { type: 'language' }).of(code)
    if (name) return name
  } catch {
    /* Fallback unten */
  }
  return code
}

/** Eigenname einer App-Sprache, z. B. Deutsch, 日本語. */
export function localeNativeName(locale: Locale): string {
  try {
    const name = new Intl.DisplayNames([locale], { type: 'language' }).of(locale)
    if (name) return name.charAt(0).toUpperCase() + name.slice(1)
  } catch {
    /* Fallback unten */
  }
  return locale
}
