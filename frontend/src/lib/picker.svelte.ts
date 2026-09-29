/** One app-wide folder picker; `choose()` resolves with a path or null. */
class Picker {
  open = $state(false)
  start = $state('')
  title = $state('')
  #resolve: ((path: string | null) => void) | null = null

  choose(start: string, title: string): Promise<string | null> {
    this.#resolve?.(null)
    this.start = start
    this.title = title
    this.open = true
    return new Promise((resolve) => (this.#resolve = resolve))
  }

  finish(path: string | null) {
    this.open = false
    this.#resolve?.(path)
    this.#resolve = null
  }
}

export const picker = new Picker()
