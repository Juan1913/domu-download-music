import { getSettings, listDownloads, openFolder, removeDownload, saveDownloadDir, startDownload } from './api'
import { toasts } from './toasts.svelte'
import type { Job } from './types'

const isActive = (j: Job) => j.status === 'queued' || j.status === 'running'

/** Last two folders of a path, e.g. "Música/Domu". */
export function shortPath(p: string): string {
  return p.split('/').filter(Boolean).slice(-2).join('/')
}

/** Shared download queue, polled from the backend while jobs are active. */
class Downloads {
  jobs = $state<Job[]>([])
  /** Default destination folder (server side). */
  dir = $state('')
  #timer: ReturnType<typeof setTimeout> | null = null
  #watched = new Set<string>()

  active = $derived(this.jobs.filter(isActive).length)

  /** URLs currently queued or downloading, to disable duplicate buttons. */
  busyUrls = $derived(new Set(this.jobs.filter(isActive).map((j) => j.url)))

  async refresh() {
    try {
      this.jobs = await listDownloads()
      this.#announce()
    } catch {
      // Backend restarting; the next poll catches up.
    }
    this.#schedule()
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
          toasts.push('error', `«${j.name}» falló: ${j.error ?? 'error desconocido'}`)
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

  async start(url: string, name?: string, dest?: string) {
    try {
      const job = await startDownload(url, name, dest)
      this.jobs = [job, ...this.jobs]
      this.#watched.add(job.id)
      toasts.push('info', `Descargando «${job.name}» en ${shortPath(job.dest)}`)
      this.#schedule()
    } catch (e) {
      toasts.push('error', message(e))
    }
  }

  async remove(id: string) {
    this.#watched.delete(id)
    await removeDownload(id)
    await this.refresh()
  }
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

export const downloads = new Downloads()
