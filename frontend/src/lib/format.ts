import type { Host, Quality, QualitySource } from './types'

export function bytes(n: number): string {
  if (!n) return '-'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  let v = n
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v.toFixed(v >= 100 || i === 0 ? 0 : 1)} ${units[i]}`
}

export const hostLabel: Record<Host, string> = {
  mega: 'MEGA',
  mediafire: 'MediaFire',
  pixeldrain: 'Pixeldrain',
  torrent: 'Torrent',
  gdrive: 'Google Drive',
  archive: 'Internet Archive',
}

/** Main quality text, e.g. "FLAC 24-bit / 96 kHz" or "MP3 320 kbps". */
export function qualityLabel(q: Quality): string {
  if (q.tier === 'unknown') return 'Calidad sin determinar'
  const parts = [q.format ?? (q.tier === 'lossless' ? 'Lossless' : 'MP3')]
  if (q.bits && q.sample_rate) parts.push(`${q.bits}-bit / ${+(q.sample_rate / 1000).toFixed(1)} kHz`)
  else if (q.vbr) parts.push(q.bitrate ? `VBR ~${q.bitrate} kbps` : 'VBR')
  else if (q.bitrate) parts.push(`${q.bitrate} kbps`)
  return parts.join(' ')
}

/** Short format label for the quality column: "FLAC", "MP3", "?". */
export function qualityFormat(q: Quality): string {
  if (q.tier === 'unknown') return '?'
  return q.format ?? (q.tier === 'lossless' ? 'FLAC' : 'MP3')
}

/** Secondary quality detail: "24-bit 96 kHz", "320 kbps", "VBR ~217 kbps". */
export function qualityDetail(q: Quality): string {
  if (q.bits && q.sample_rate) return `${q.bits}-bit ${+(q.sample_rate / 1000).toFixed(1)} kHz`
  if (q.vbr) return q.bitrate ? `VBR ~${q.bitrate} kbps` : 'VBR'
  if (q.bitrate) return `${q.bitrate} kbps`
  if (q.tier === 'unknown') return 'sin determinar'
  return q.tier === 'lossless' ? 'sin pérdida' : ''
}

const sourceText: Record<QualitySource, string> = {
  stream: 'verificada en el audio',
  files: 'verificada por los archivos',
  filename: 'según el nombre del archivo',
  page: 'según la página',
  size: 'estimada por tamaño',
  none: '',
}

export function qualitySource(q: Quality): string {
  return sourceText[q.source]
}

/** Worth offering the exact analysis: MP3s with unknown bitrate, and torrents
 * whose content hasn't been listed yet. */
export function needsProbe(q: Quality, host: Host): boolean {
  if (host === 'torrent') return q.source !== 'files' && q.source !== 'stream'
  return q.tier !== 'lossless' && !q.bitrate && q.source !== 'stream'
}

export function isVerifiedQuality(q: Quality): boolean {
  return q.source === 'stream' || q.source === 'files'
}

export function domain(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return url
  }
}

export function speed(bps: number): string {
  return `${bytes(bps)}/s`
}

/** "3 min", "45 s", "1 h 12 min". */
export function duration(seconds: number): string {
  const s = Math.round(seconds)
  if (s < 60) return `${s} s`
  const m = Math.round(s / 60)
  if (m < 60) return `${m} min`
  return `${Math.floor(m / 60)} h ${m % 60} min`
}

/** "hace 5 min", "ayer", "12 sept". From a unix timestamp in seconds. */
export function ago(unix: number): string {
  const diff = Date.now() / 1000 - unix
  if (diff < 60) return 'ahora mismo'
  if (diff < 3600) return `hace ${Math.floor(diff / 60)} min`
  if (diff < 86400) return `hace ${Math.floor(diff / 3600)} h`
  if (diff < 172800) return 'ayer'
  return new Date(unix * 1000).toLocaleDateString('es', { day: 'numeric', month: 'short' })
}
