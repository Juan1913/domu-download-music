/** Per-browser preferences (conveniences only; nothing critical lives here). */

export type Theme = 'system' | 'light' | 'dark'

function read(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value)
  } catch {
    // Storage blocked (private mode): the preference lasts this session only.
  }
}

class Prefs {
  theme = $state<Theme>((read('theme') as Theme) ?? 'system')
  deep = $state(read('deep') !== '0')

  setTheme(t: Theme) {
    this.theme = t
    write('theme', t)
    applyTheme(t)
  }

  setDeep(on: boolean) {
    this.deep = on
    write('deep', on ? '1' : '0')
  }
}

/** `data-theme` overrides the system scheme; "system" removes it. */
export function applyTheme(t: Theme) {
  const root = document.documentElement
  if (t === 'system') delete root.dataset.theme
  else root.dataset.theme = t
}

export const prefs = new Prefs()
