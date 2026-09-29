const KEY = 'recent-searches'
const MAX = 8

export interface Recent {
  q: string
  /** MusicBrainz release-group id of one of the artist's albums, for art. */
  cover: string | null
}

function load(): Recent[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]')
    if (!Array.isArray(v)) return []
    // Older versions stored plain strings.
    return v
      .map((x) => (typeof x === 'string' ? { q: x, cover: null } : x))
      .filter((x): x is Recent => typeof x?.q === 'string')
      .slice(0, MAX)
  } catch {
    return []
  }
}

/** Recent searches, kept per browser (a convenience, not critical data). */
class Recents {
  items = $state<Recent[]>(load())

  add(q: string) {
    const norm = q.trim()
    if (!norm) return
    const prev = this.items.find((x) => x.q.toLowerCase() === norm.toLowerCase())
    this.items = [{ q: norm, cover: prev?.cover ?? null }, ...this.items.filter((x) => x !== prev)].slice(0, MAX)
    this.#save()
  }

  setCover(q: string, cover: string | null) {
    const item = this.items.find((x) => x.q.toLowerCase() === q.trim().toLowerCase())
    if (!item || !cover || item.cover === cover) return
    item.cover = cover
    this.#save()
  }

  #save() {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.items))
    } catch {
      // Storage unavailable: recents simply won't persist.
    }
  }
}

export const recents = new Recents()
