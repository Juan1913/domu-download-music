import { getSettings, listDownloads, openFolder, removeDownload, saveDownloadDir, startDownload } from './api'
import type { Job } from './types'

/** Shared download queue state, polled from the backend while jobs are active. */
class Downloads {
  jobs = $state<Job[]>([])
  error = $state<string | null>(null)
  /** Default destination folder (server side). */
  dir = $state('')
  #timer: ReturnType<typeof setTimeout> | null = null

  active = $derived(this.jobs.filter((j) => j.status === 'queued' || j.status === 'running').length)

  /** URLs currently queued or downloading, to disable duplicate buttons. */
  busyUrls = $derived(new Set(this.jobs.filter((j) => j.status === 'queued' || j.status === 'running').map((j) => j.url)))

  async refresh() {
    try {
      this.jobs = await listDownloads()
    } catch {
      // Backend restarting; the next poll will catch up.
    }
    this.#schedule()
  }

  #schedule() {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => this.refresh(), this.active > 0 ? 1000 : 5000)
  }

  async loadSettings() {
    try {
      this.dir = (await getSettings()).download_dir
    } catch {
      // Shown as empty; the next refresh will retry.
    }
  }

  async setDir(path: string) {
    this.error = null
    try {
      this.dir = (await saveDownloadDir(path)).download_dir
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e)
    }
  }

  async open(id: string) {
    this.error = null
    try {
      await openFolder(id)
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e)
    }
  }

  async start(url: string, name?: string, dest?: string) {
    this.error = null
    try {
      const job = await startDownload(url, name, dest)
      this.jobs = [job, ...this.jobs]
      this.#schedule()
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e)
    }
  }

  async remove(id: string) {
    await removeDownload(id)
    await this.refresh()
  }
}

export const downloads = new Downloads()
