<script lang="ts">
  import ArrowLeft from 'phosphor-svelte/lib/ArrowLeftIcon'
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import { type AlbumStats, kindLabel } from './albumStats'
  import Cover from './Cover.svelte'
  import { downloads } from './downloads.svelte'
  import { hostLabel, qualityLabel } from './format'
  import type { Album, SearchResult } from './types'

  let {
    album,
    artist,
    stats,
    best,
    onback,
  }: { album: Album; artist: string; stats: AlbumStats | undefined; best: SearchResult | null; onback: () => void } =
    $props()
</script>

<section class="album">
  <button class="back" onclick={onback}><ArrowLeft size={16} /> Discografía</button>
  <div class="head">
    <div class="art"><Cover id={album.id} url={album.cover_url} /></div>
    <div class="text">
      <p class="kicker">{kindLabel[album.kind]}{album.year ? ` de ${album.year}` : ''}</p>
      <h1>{album.title}</h1>
      <p class="by">{artist}</p>
      {#if stats}
        <p class="counts mono">
          {stats.total} {stats.total === 1 ? 'enlace' : 'enlaces'}
          {#if stats.lossless}<b>{stats.lossless} FLAC</b>{/if}
          {#if stats.lossy}<span>{stats.lossy} MP3</span>{/if}
        </p>
      {/if}
      {#if best}
        <div class="cta">
          <button class="btn primary big" disabled={downloads.busyUrls.has(best.url)} onclick={() => downloads.start(best.url, { name: album.title, cover: album.id })}>
            <DownloadSimple size={18} weight="bold" />
            Descargar la mejor versión
          </button>
          <span class="hint">{qualityLabel(best.quality)} en {hostLabel[best.host]}</span>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .album { margin: 18px 0 24px; }
  .back { display: inline-flex; align-items: center; gap: 6px; margin-bottom: 18px; padding: 6px 10px 6px 6px; border: none; border-radius: var(--r-sm); background: none; font: inherit; font-size: 13px; font-weight: 550; color: var(--text-2); cursor: pointer; }
  .back:hover { background: var(--surface-2); color: var(--text); }
  .head { display: flex; align-items: flex-end; gap: 28px; }
  .art { flex: none; width: 220px; height: 220px; border-radius: 12px; overflow: hidden; box-shadow: 0 20px 60px rgb(0 0 0 / 0.4); }
  .text { min-width: 0; }
  .kicker { margin: 0; font-size: 12.5px; font-weight: 600; color: var(--text-2); }
  h1 { margin: 4px 0 0; font-size: clamp(28px, 4vw, 46px); font-weight: 750; letter-spacing: -0.04em; line-height: 1.05; overflow-wrap: anywhere; }
  .by { margin: 6px 0 0; font-size: 15px; font-weight: 550; text-transform: capitalize; }
  .counts { display: flex; gap: 10px; margin: 12px 0 0; font-size: 12.5px; color: var(--text-3); }
  .counts b { color: var(--accent); font-weight: 650; }
  .cta { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; margin-top: 18px; }
  .big { height: 42px; padding: 0 20px; font-size: 14px; border-radius: 999px; }
  .hint { font-size: 12.5px; color: var(--text-3); }
  @media (max-width: 640px) {
    .head { flex-direction: column; align-items: flex-start; gap: 18px; }
    .art { width: 160px; height: 160px; }
  }
</style>
