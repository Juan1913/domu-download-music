export type Host = 'mega' | 'mediafire' | 'pixeldrain' | 'torrent' | 'gdrive' | 'archive'
export type Tier = 'lossless' | 'lossy' | 'unknown'
export type QualitySource = 'stream' | 'files' | 'filename' | 'page' | 'size' | 'none'

export interface RemoteFile {
  name: string
  size: number
}

export interface Quality {
  tier: Tier
  format: string | null
  bitrate: number | null
  vbr: boolean
  bits: number | null
  sample_rate: number | null
  source: QualitySource
}

export interface SearchResult {
  id: string
  host: Host
  kind: 'file' | 'folder'
  url: string
  name: string
  album: string
  size: number
  file_count: number
  files: RemoteFile[]
  quality: Quality
  page_url: string
  page_title: string
  score: number
  /** Torrents only: peers confirmed to hold every piece / only part of it. */
  seeders: number | null
  leechers: number | null
  /** Discography album this result belongs to. */
  album_match: string | null
}

export interface Album {
  /** MusicBrainz release-group id; cover art is looked up with it. Empty for
   * albums MusicBrainz lacks (requested from a genre page). */
  id: string
  /** Art from another source (Discogs) when there is no MusicBrainz id. */
  cover_url?: string
  title: string
  year: number | null
  kind: 'Album' | 'EP' | 'Live' | 'Compilation'
}

export interface Discography {
  artist: string
  disambiguation: string
  albums: Album[]
}

export interface Progress {
  pages_total: number
  pages_done: number
  links_found: number
  links_checked: number
  links_valid: number
  links_dead: number
}

export type SearchEvent =
  | { type: 'status'; message: string }
  | { type: 'warning'; message: string }
  | { type: 'discography'; discography: Discography }
  | ({ type: 'progress' } & Progress)
  | ({ type: 'done' } & Progress)
  | { type: 'result'; result: SearchResult }

export type JobStatus = 'queued' | 'running' | 'done' | 'error' | 'cancelled'

export interface Job {
  id: string
  url: string
  name: string
  status: JobStatus
  bytes_total: number
  bytes_done: number
  files_total: number
  files_done: number
  current_file: string
  path: string
  /** Folder the job downloads into. */
  dest: string
  error: string | null
  created_at: number
  finished_at: number | null
  /** Album art (MusicBrainz release-group id), when known. */
  cover: string | null
}

export interface CheckResponse {
  valid: boolean
  url: string
  error?: string
  host?: Host
  kind?: 'file' | 'folder'
  info?: { name: string; size: number; files: RemoteFile[]; inner: string[] }
  quality?: Quality
}

/** Screens reachable from the sidebar. */
export type View = 'search' | 'genres' | 'downloads' | 'check' | 'settings' | 'help'

export interface DirListing {
  path: string
  parent: string | null
  dirs: string[]
  shortcuts: { label: string; path: string }[]
}

/** A genre is a Discogs query plus client-side rules (see backend genres.rs). */
export interface GenreDef {
  id: string
  name: string
  description: string
  genre: string | null
  style: string | null
  require_styles: string[]
  exclude_styles: string[]
  exclude_genres: string[]
  country: string | null
  years: [number, number] | null
  screen_rac: boolean
  builtin: boolean
}

export interface GenreAlbum {
  master_id: number
  artist: string
  title: string
  year: number | null
  country: string | null
  styles: string[]
  cover: string | null
  have: number
}

export interface GenreResult {
  genre: GenreDef
  albums: GenreAlbum[]
  artists: { name: string; albums: number; have: number }[]
  hidden: { artist: string; reason: string }[]
  discogs_total: number
}
