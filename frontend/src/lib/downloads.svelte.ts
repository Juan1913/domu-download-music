import {
  clearFinished,
  getSettings,
  listDownloads,
  openDownloadDir,
  openFolder,
  removeDownload,
  saveDownloadDir,
  type StartOptions,
  startDownload,
} from './api'
import { toasts } from './toasts.svelte'
import type { Job } from './types'

export const isActive = (j: Job) => j.status === 'queued' || j.status === 'running'

/** Last two folders of a path, e.g. "Música/Domu". */
export function shortPath(p: string): string {
  return p.split('/').filter(Boolean).slice(-2).join('/')
}

export interface Rate {
  /** Bytes per second, smoothed. */
  bps: number
  /** Seconds left at the current rate, if it can be estimated. */
  eta: number | null
}

/** Shared download queue, polled from the backend while jobs are active. */
class Downloads {
  jobs = $state<Job[]>([])
  /** Default destination folder (server side). */
  dir = $state('')
  rates = $state<Record<string, Rate>>({})
  #timer: ReturnType<typeof setTimeout> | null = null
  #watched = new Set<string>()
  #last = new Map<string, { bytes: number; at: number }>()

  active = $derived(this.jobs.filter(isActive).length)
  finished = $derived(this.jobs.filter((j) => !isActive(j)).length)

  /** URLs currently queued or downloading, to disable duplicate buttons. */
  busyUrls = $derived(new Set(this.jobs.filter(isActive).map((j) => j.url)))

  async refresh() {
    try {
      this.jobs = await listDownloads()
      this.#measure()
      this.#announce()
    } catch {
      // Backend restarting; the next poll catches up.
    }
    this.#schedule()
  }

  /** Download speed from the byte counters between two polls (EMA-smoothed). */
  #measure() {
    const now = performance.now()
    const next: Record<string, Rate> = {}
    for (const j of this.jobs) {
      if (j.status !== 'running') {
        this.#last.delete(j.id)
        continue
      }
      const prev = this.#last.get(j.id)
      this.#last.set(j.id, { bytes: j.bytes_done, at: now })
      if (!prev || now <= prev.at) continue
      const instant = Math.max(0, ((j.bytes_done - prev.bytes) * 1000) / (now - prev.at))
      const old = this.rates[j.id]?.bps
      const bps = old === undefined ? instant : old * 0.6 + instant * 0.4
      const left = j.bytes_total - j.bytes_done
      next[j.id] = { bps, eta: bps > 1024 && j.bytes_total > 0 ? left / bps : null }
    }
    this.rates = next
  }

  /** Toasts for jobs we saw running that just finished or failed. */
  #announce() {
    for (const j of this.jobs) {
      if (isActive(j)) {
        this.#watched.add(j.id)
      } else if (this.#watched.delete(j.id)) {
        if (j.status === 'done') {
          toasts.push('success', `«${j.name}» descargado`, { label: 'Abrir carpeta', run: () => this.open(j.id) })
        } else if (j.status === 'error') {
          toasts.push('error', `«${j.name}» falló: ${j.error ?? 'error desconocido'}`, {
            label: 'Reintentar',
            run: () => this.retry(j),
          })
        }
      }
    }
  }

  #schedule() {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => this.refresh(), this.active > 0 ? 1000 : 5000)
  }

  async loadSettings() {
    try {
      this.dir = (await getSettings()).download_dir
    } catch {
      // Shown as empty until the backend answers.
    }
  }

  async setDir(path: string) {
    try {
      this.dir = (await saveDownloadDir(path)).download_dir
      toasts.push('success', `Las descargas irán a ${shortPath(this.dir)}`)
    } catch (e) {
      toasts.push('error', message(e))
    }
  }

  async open(id: string) {
    try {
      await openFolder(id)
    } catch (e) {
      toasts.push('error', message(e))
    }
  }

  async openDir() {
    try {
      await openDownloadDir()
    } catch (e) {
      toasts.push('error', message(e))
    }
  }

  async start(url: string, opts: StartOptions = {}) {
    try {
      const job = await startDownload(url, opts)
      this.jobs = [job, ...this.jobs]
      this.#watched.add(job.id)
      toasts.push('info', `Descargando «${job.name}» en ${shortPath(job.dest)}`)
      this.#schedule()
    } catch (e) {
      toasts.push('error', message(e))
    }
  }

  /** Starts the same download again (same folder and art), dropping the old entry. */
  async retry(job: Job) {
    await removeDownload(job.id).catch(() => {})
    await this.start(job.url, { name: job.name, dest: job.dest, cover: job.cover })
  }

  async remove(id: string) {
    this.#watched.delete(id)
    await removeDownload(id)
    await this.refresh()
  }

  async clear() {
    try {
      const { removed } = await clearFinished()
      toasts.push('info', removed === 1 ? 'Se quitó 1 descarga de la lista' : `Se quitaron ${removed} descargas de la lista`)
      await this.refresh()
    } catch (e) {
      toasts.push('error', message(e))
    }
  }
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

export const downloads = new Downloads()
