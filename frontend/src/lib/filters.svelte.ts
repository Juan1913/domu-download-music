import { isVerifiedQuality } from './format'
import type { Host, Quality, SearchResult } from './types'

/** Ordered quality levels; a "minimum quality" filter keeps everything at or above. */
export const levels = [
  { id: 0, label: 'Cualquier calidad' },
  { id: 2, label: 'MP3 192 kbps o más' },
  { id: 3, label: 'MP3 256 kbps o más' },
  { id: 4, label: 'MP3 320 kbps o VBR alto' },
  { id: 5, label: 'Lossless (FLAC, ALAC…)' },
  { id: 6, label: 'Hi-Res 24 bits' },
] as const

/**
 * 6 hi-res lossless, 5 lossless, 4 MP3 320 (or VBR averaging ~245+),
 * 3 256+, 2 192+, 1 lower or unknown bitrate, 0 unknown format.
 */
export function level(q: Quality): number {
  if (q.tier === 'lossless') return (q.bits ?? 16) >= 24 ? 6 : 5
  if (q.tier === 'unknown') return 0
  const kbps = q.bitrate ?? 0
  if (kbps >= 300 || (q.vbr && kbps >= 245)) return 4
  if (kbps >= 256) return 3
  if (kbps >= 192) return 2
  return 1
}

/** Display format: "FLAC", "MP3"… or "?" when it couldn't be determined. */
export function formatOf(q: Quality): string {
  if (q.tier === 'unknown') return '?'
  return q.format ?? (q.tier === 'lossless' ? 'FLAC' : 'MP3')
}

/** Result filters shared by the album grid and every link list. */
class Filters {
  formats = $state<Set<string>>(new Set())
  hosts = $state<Set<Host>>(new Set())
  minLevel = $state(0)
  verifiedOnly = $state(false)

  active = $derived(this.formats.size + this.hosts.size + (this.minLevel > 0 ? 1 : 0) + (this.verifiedOnly ? 1 : 0))

  matches = (r: SearchResult): boolean =>
    (this.formats.size === 0 || this.formats.has(formatOf(r.quality))) &&
    (this.hosts.size === 0 || this.hosts.has(r.host)) &&
    level(r.quality) >= this.minLevel &&
    (!this.verifiedOnly || isVerifiedQuality(r.quality))

  toggleFormat(f: string) {
    const next = new Set(this.formats)
    if (next.has(f)) next.delete(f)
    else next.add(f)
    this.formats = next
  }

  toggleHost(h: Host) {
    const next = new Set(this.hosts)
    if (next.has(h)) next.delete(h)
    else next.add(h)
    this.hosts = next
  }

  reset() {
    this.formats = new Set()
    this.hosts = new Set()
    this.minLevel = 0
    this.verifiedOnly = false
  }
}

export const filters = new Filters()
