/**
 * Zentrale Update-Logik: Quassel-App (GitLab / Tauri-Updater) + whisper.cpp
 */
import { invoke } from '@tauri-apps/api/core'
import type { Locale } from './i18n'
import { t } from './i18n'

export interface AppUpdateInfo {
  currentVersion: string
  latestVersion?: string
  updateAvailable: boolean
  releaseUrl?: string
  releaseNotes?: string
  error?: string
}

export interface WhisperUpdateInfo {
  installed: boolean
  updateAvailable: boolean
  installedRelease?: string | null
  latestRelease?: string
  path?: string
  reason?: string
}

export interface UpdateSnapshot {
  app: AppUpdateInfo
  whisper: WhisperUpdateInfo
}

let lastSnapshot: UpdateSnapshot | null = null

export function getLastUpdateSnapshot(): UpdateSnapshot | null {
  return lastSnapshot
}

export type UpdateProgressHandler = (detail: {
  component: 'app' | 'whisper'
  stage?: string
  percent?: number | null
}) => void

export async function checkAllUpdates(configuredWhisperPath: string | null): Promise<UpdateSnapshot> {
  const snapshot = await invoke<UpdateSnapshot>('check_all_updates', {
    configuredPath: configuredWhisperPath
  })
  lastSnapshot = snapshot
  return snapshot
}

export async function installAppUpdate(
  releaseUrl?: string,
  onProgress?: UpdateProgressHandler
): Promise<'relaunch' | 'browser' | 'none'> {
  onProgress?.({ component: 'app', stage: 'check' })
  try {
    const { check } = await import('@tauri-apps/plugin-updater')
    const { relaunch } = await import('@tauri-apps/plugin-process')
    const update = await check()
    if (update?.available) {
      onProgress?.({ component: 'app', stage: 'download', percent: 0 })
      await update.downloadAndInstall(
        (event) => {
          if (event.event === 'Started') {
            onProgress?.({ component: 'app', stage: 'download', percent: 0 })
          } else if (event.event === 'Progress') {
            onProgress?.({ component: 'app', stage: 'download', percent: null })
          } else if (event.event === 'Finished') {
            onProgress?.({ component: 'app', stage: 'install', percent: 100 })
          }
        },
        { restartAfterInstall: true }
      )
      // Windows: passive NSIS startet/beendet die App selbst — relaunch() wäre ein zweiter Start.
      const isWindows = /Windows/i.test(navigator.userAgent)
      if (!isWindows) {
        await relaunch()
      }
      return 'relaunch'
    }
  } catch (e) {
    console.warn('[Quassel] In-App-Updater nicht verfügbar (Signierung/latest.json?):', e)
  }

  const url = releaseUrl ?? lastSnapshot?.app.releaseUrl
  if (url) {
    await invoke('open_external_url', { url })
    return 'browser'
  }
  return 'none'
}

export async function installWhisperBinaries(
  configuredWhisperPath: string | null,
  engineId = 'whisper'
): Promise<void> {
  await invoke(`plugin:local-transcribe|update_runtime`, { engineId })
  void configuredWhisperPath
}

export function formatAppUpdateLine(locale: Locale, app: AppUpdateInfo): string {
  if (app.error) {
    return `${t(locale, 'updateApp')}: ${app.currentVersion} — ${app.error}`
  }
  if (app.updateAvailable && app.latestVersion) {
    return t(locale, 'updateAppAvailable')
      .replace('{current}', app.currentVersion)
      .replace('{latest}', app.latestVersion)
  }
  const latest = app.latestVersion ?? app.currentVersion
  return t(locale, 'updateAppCurrent')
    .replace('{current}', app.currentVersion)
    .replace('{latest}', latest)
}

export function formatWhisperUpdateLine(locale: Locale, whisper: WhisperUpdateInfo): string {
  if (!whisper.installed) {
    return t(locale, 'updateWhisperMissing')
  }
  if (whisper.updateAvailable && whisper.latestRelease) {
    return t(locale, 'updateWhisperAvailable')
      .replace('{installed}', whisper.installedRelease ?? '?')
      .replace('{latest}', whisper.latestRelease)
  }
  if (whisper.latestRelease) {
    return t(locale, 'updateWhisperCurrent').replace('{version}', whisper.latestRelease)
  }
  return t(locale, 'whisperNotInstalled')
}