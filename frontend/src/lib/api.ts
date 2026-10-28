import type { CheckResponse, DirListing, GenreDef, GenreResult, Job, Quality, RemoteFile, SearchEvent } from './types'

async function json<T>(resp: Response): Promise<T> {
  const body = await resp.json().catch(() => ({}))
  if (!resp.ok) throw new Error(body.error ?? `HTTP ${resp.status}`)
  return body as T
}

/** Opens the streaming search. Returns a function that stops it. */
export function search(
  query: string,
  deep: boolean,
  onEvent: (e: SearchEvent) => void,
  onError: () => void,
  album?: string,
): () => void {
  const extra = album ? `&album=${encodeURIComponent(album)}` : ''
  const es = new EventSource(`/api/search?q=${encodeURIComponent(query)}&deep=${deep ? 1 : 0}${extra}`)
  es.onmessage = (msg) => {
    const event = JSON.parse(msg.data) as SearchEvent
    onEvent(event)
    if (event.type === 'done') es.close()
  }
  es.onerror = () => {
    es.close()
    onError()
  }
  return () => es.close()
}

export async function checkLink(url: string): Promise<CheckResponse> {
  return json(await fetch('/api/check', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ url }) }))
}

export interface ProbeResult {
  quality: Quality
  /** Torrents: the file list fetched from peers. */
  files?: RemoteFile[]
  size?: number
}

/** Exact quality: reads the first audio file of an archive, or a torrent's file list. */
export async function probeQuality(url: string): Promise<ProbeResult> {
  return json(
    await fetch('/api/probe', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ url }) }),
  )
}

const post = (url: string, body: unknown, method = 'POST') =>
  fetch(url, { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

export interface StartOptions {
  name?: string
  /** Overrides the default download folder for this job. */
  dest?: string
  /** Album art id to show next to the download. */
  cover?: string | null
}

export async function startDownload(url: string, opts: StartOptions = {}): Promise<Job> {
  return json(await post('/api/downloads', { url, ...opts }))
}

export async function clearFinished(): Promise<{ removed: number }> {
  return json(await fetch('/api/downloads/clear', { method: 'POST' }))
}

export async function openDownloadDir(): Promise<void> {
  const resp = await fetch('/api/settings/open-dir', { method: 'POST' })
  if (!resp.ok) throw new Error((await resp.json().catch(() => ({}))).error ?? 'No se pudo abrir la carpeta')
}

export async function openFolder(id: string): Promise<void> {
  const resp = await fetch(`/api/downloads/${id}/open`, { method: 'POST' })
  if (!resp.ok) throw new Error((await resp.json().catch(() => ({}))).error ?? 'No se pudo abrir la carpeta')
}

export async function getSettings(): Promise<{ download_dir: string }> {
  return json(await fetch('/api/settings'))
}

export async function saveDownloadDir(download_dir: string): Promise<{ download_dir: string }> {
  return json(await post('/api/settings', { download_dir }, 'PUT'))
}

export async function listDirs(path?: string): Promise<DirListing> {
  return json(await fetch(`/api/fs${path ? `?path=${encodeURIComponent(path)}` : ''}`))
}

export async function makeDir(parent: string, name: string): Promise<{ path: string }> {
  return json(await post('/api/fs/mkdir', { parent, name }))
}

export async function listDownloads(): Promise<Job[]> {
  return json(await fetch('/api/downloads'))
}

export async function removeDownload(id: string): Promise<void> {
  await fetch(`/api/downloads/${id}`, { method: 'DELETE' })
}

export async function listGenres(): Promise<{ genres: GenreDef[]; blocked: string[] }> {
  return json(await fetch('/api/genres'))
}

export async function saveGenre(def: GenreDef): Promise<GenreDef> {
  return json(await post('/api/genres', def))
}

export async function deleteGenre(id: string): Promise<void> {
  const resp = await fetch(`/api/genres/${encodeURIComponent(id)}`, { method: 'DELETE' })
  if (!resp.ok) throw new Error((await resp.json().catch(() => ({}))).error ?? 'No se pudo borrar')
}

/** Hide (`true`) or force-show (`false`) an artist in screened genres. */
export async function blockArtist(artist: string, blocked: boolean): Promise<void> {
  const resp = await post('/api/genres/block', { artist, blocked })
  if (!resp.ok) throw new Error((await resp.json().catch(() => ({}))).error ?? 'No se pudo guardar')
}

export type GenreEvent =
  | { type: 'status'; message: string }
  | { type: 'error'; message: string }
  | { type: 'result'; result: GenreResult }

/** Explores a genre (Discogs + RAC screen), streaming progress. Returns a stop function. */
export function exploreGenre(id: string, onEvent: (e: GenreEvent) => void): () => void {
  const es = new EventSource(`/api/genres/${encodeURIComponent(id)}/explore`)
  es.onmessage = (msg) => {
    const ev = JSON.parse(msg.data) as GenreEvent
    onEvent(ev)
    if (ev.type !== 'status') es.close()
  }
  es.onerror = () => {
    es.close()
    onEvent({ type: 'error', message: 'Se perdió la conexión con el servidor.' })
  }
  return () => es.close()
}
