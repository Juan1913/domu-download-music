import type { Album, SearchResult } from './types'

export interface AlbumStats {
  lossless: number
  lossy: number
  total: number
}

/** Links per discography album, keyed by album title. */
export function albumStats(results: SearchResult[]): Map<string, AlbumStats> {
  const m = new Map<string, AlbumStats>()
  for (const r of results) {
    if (!r.album_match) continue
    const s = m.get(r.album_match) ?? { lossless: 0, lossy: 0, total: 0 }
    s.total++
    if (r.quality.tier === 'lossless') s.lossless++
    else if (r.quality.tier === 'lossy') s.lossy++
    m.set(r.album_match, s)
  }
  return m
}

export type AlbumGroup = 'studio' | 'live' | 'compilation'

export const groupOf = (a: Album): AlbumGroup =>
  a.kind === 'Live' ? 'live' : a.kind === 'Compilation' ? 'compilation' : 'studio'

export const kindLabel: Record<Album['kind'], string> = {
  Album: 'Álbum',
  EP: 'EP',
  Live: 'Directo',
  Compilation: 'Recopilatorio',
}
