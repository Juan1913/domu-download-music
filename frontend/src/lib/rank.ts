import type { SearchResult, Tier } from './types'

const tierRank: Record<Tier, number> = { lossless: 0, lossy: 1, unknown: 2 }
const sourceRank = { stream: 0, files: 1, filename: 2, page: 3, size: 4, none: 5 }

/** Best first: lossless over MP3, then bit depth, bitrate, and how sure we are. */
export function byQuality(a: SearchResult, b: SearchResult): number {
  return (
    tierRank[a.quality.tier] - tierRank[b.quality.tier] ||
    (b.quality.bits ?? 0) - (a.quality.bits ?? 0) ||
    (b.quality.bitrate ?? 0) - (a.quality.bitrate ?? 0) ||
    sourceRank[a.quality.source] - sourceRank[b.quality.source]
  )
}

export type Sort = 'quality' | 'relevance' | 'size'

export function sortResults(list: SearchResult[], sort: Sort): SearchResult[] {
  return [...list].sort((a, b) => {
    if (sort === 'size') return b.size - a.size
    if (sort === 'relevance') return b.score - a.score || byQuality(a, b)
    return byQuality(a, b) || b.score - a.score || a.album.localeCompare(b.album)
  })
}

export interface Group {
  lead: SearchResult
  mirrors: SearchResult[]
}

/** The same file (name without extension + exact size) on several hosts or
 * pages collapses into one group; the first (best-ranked) copy leads. */
export function groupMirrors(sorted: SearchResult[]): Group[] {
  const byKey = new Map<string, Group>()
  for (const r of sorted) {
    const stem = r.name.toLowerCase().replace(/\.[a-z0-9]{2,4}$/, '').trim()
    const key = r.host !== 'torrent' && r.size > 0 && stem ? `${stem}|${r.size}` : r.id
    const g = byKey.get(key)
    if (g) g.mirrors.push(r)
    else byKey.set(key, { lead: r, mirrors: [] })
  }
  return [...byKey.values()]
}
