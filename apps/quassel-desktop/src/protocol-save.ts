import { invoke } from '@tauri-apps/api/core'
import { save } from '@tauri-apps/plugin-dialog'
import type { Locale } from './i18n'
import { t } from './i18n'
import { formatProtocolText, protocolHasContent } from './protocol'

export async function saveProtocolToFile(_locale: Locale): Promise<boolean> {
  if (!protocolHasContent()) return false
  const text = formatProtocolText(true)
  const defaultPath = `Quassel-Protokoll-${new Date().toISOString().slice(0, 10)}.txt`
  const path = await save({
    filters: [{ name: 'Text', extensions: ['txt'] }],
    defaultPath
  })
  if (!path) return false
  await invoke('write_text_file', { path, contents: text })
  return true
}

export async function promptSaveProtocolOnQuit(locale: Locale): Promise<'saved' | 'skipped' | 'cancelled'> {
  if (!protocolHasContent()) return 'skipped'
  if (!confirm(t(locale, 'quitSaveProtocolMessage'))) {
    return 'skipped'
  }
  const ok = await saveProtocolToFile(locale)
  return ok ? 'saved' : 'cancelled'
}