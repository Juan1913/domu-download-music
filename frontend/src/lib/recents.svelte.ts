const KEY = 'recent-searches'
const MAX = 8

function load(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]')
    return Array.isArray(v) ? v.filter((x) => typeof x === 'string').slice(0, MAX) : []
  } catch {
    return []
  }
}

/** Recent searches, kept per browser (a convenience, not critical data). */
class Recents {
  items = $state<string[]>(load())

  add(q: string) {
    const norm = q.trim()
    if (!norm) return
    this.items = [norm, ...this.items.filter((x) => x.toLowerCase() !== norm.toLowerCase())].slice(0, MAX)
    try {
      localStorage.setItem(KEY, JSON.stringify(this.items))
    } catch {
      // Storage unavailable: recents simply won't persist.
    }
  }
}

export const recents = new Recents()
