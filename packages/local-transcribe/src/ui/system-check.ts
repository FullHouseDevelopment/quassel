import type { HardwareProfile, Recommendation } from '../types'

export interface SystemCheckLabels {
  title: string
  ram: string
  cpu: string
  os: string
  ffmpegOk: string
  ffmpegMissing: string
  ffmpegUnknown: string
  recommended: string
  hintLowRam: string
}

export function renderSystemCheck(
  root: HTMLElement,
  profile: HardwareProfile,
  recommendation: Recommendation,
  recommendationLabel: string,
  ffmpegOk: boolean | null,
  labels: SystemCheckLabels
): void {
  const ffmpegLine =
    ffmpegOk === true
      ? labels.ffmpegOk
      : ffmpegOk === false
        ? labels.ffmpegMissing
        : labels.ffmpegUnknown

  const lowRam = profile.ram_gb < 8 ? `<p class="system-check-warn">${labels.hintLowRam}</p>` : ''

  root.innerHTML = `
    <h3 class="system-check-title">${labels.title}</h3>
    <ul class="system-check-list">
      <li>${labels.ram}: <strong>${profile.ram_gb} GB</strong></li>
      <li>${labels.cpu}: <strong>${profile.cpu_logical}</strong></li>
      <li>${labels.os}: ${profile.os} (${profile.arch})</li>
      <li>${ffmpegLine}</li>
      <li>${labels.recommended}: <strong>${escapeHtml(recommendationLabel)}</strong><br><span class="system-check-reason">${escapeHtml(recommendation.reason)}</span></li>
    </ul>
    ${lowRam}
  `
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
}