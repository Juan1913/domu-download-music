<script lang="ts">
  import ArrowClockwise from 'phosphor-svelte/lib/ArrowClockwiseIcon'
  import Cover from './Cover.svelte'
  import type { Progress } from './types'

  let {
    name,
    disambiguation = '',
    coverId = null,
    albumsFound = 0,
    albumsTotal = 0,
    lossless = 0,
    lossy = 0,
    torrents = 0,
    progress = null,
    status = '',
    running = false,
    connectionLost = false,
    onretry,
  }: {
    name: string
    disambiguation?: string
    coverId?: string | null
    albumsFound?: number
    albumsTotal?: number
    lossless?: number
    lossy?: number
    torrents?: number
    progress?: Progress | null
    status?: string
    running?: boolean
    connectionLost?: boolean
    onretry: () => void
  } = $props()

  // Same 250px image as the album grid: already cached, and it's blurred anyway.
  const art = $derived(coverId ? `https://coverartarchive.org/release-group/${coverId}/front-250` : null)
</script>

<section class="hero" class:has-art={!!art}>
  {#if art}<img class="backdrop" src={art} alt="" aria-hidden="true" />{/if}
  <div class="shade" aria-hidden="true"></div>

  <div class="content">
    <div class="art"><Cover id={coverId} /></div>
    <div class="text">
      <p class="kicker">Artista</p>
      <h1>{name}</h1>
      {#if disambiguation}<p class="dis">{disambiguation}</p>{/if}

      <ul class="chips" aria-label="Resumen">
        {#if albumsTotal}
          <li><b class="mono">{albumsFound}</b> de <span class="mono">{albumsTotal}</span> discos</li>
        {/if}
        <li class="l"><b class="mono">{lossless}</b> FLAC</li>
        <li><b class="mono">{lossy}</b> MP3</li>
        {#if torrents}<li><b class="mono">{torrents}</b> torrents</li>{/if}
      </ul>

      {#if status || progress}
        <p class="status" class:live={running}>
          {#if status}{status}{/if}
          {#if progress}
            <span class="mono meta">
              {progress.links_checked}/{progress.links_found} enlaces comprobados, {progress.links_dead} caídos ocultos
            </span>
          {/if}
          {#if connectionLost}
            <button class="retry" onclick={onretry}><ArrowClockwise size={14} /> Reintentar</button>
          {/if}
        </p>
      {/if}
    </div>
  </div>
</section>

<style>
  .hero {
    position: relative;
    overflow: hidden;
    margin: 22px 0 28px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: radial-gradient(120% 140% at 100% 0%, var(--accent-soft), transparent 60%), var(--surface);
    isolation: isolate;
  }
  .backdrop {
    position: absolute;
    inset: -40px;
    width: calc(100% + 80px);
    height: calc(100% + 80px);
    object-fit: cover;
    filter: blur(48px) saturate(1.4);
    opacity: 0.55;
    z-index: -2;
    animation: fade 0.8s var(--ease);
  }
  .shade {
    position: absolute;
    inset: 0;
    z-index: -1;
    background: linear-gradient(90deg, rgb(0 0 0 / 0.55), rgb(0 0 0 / 0.15) 70%);
  }
  .hero:not(.has-art) .shade { display: none; }
  .content { display: flex; align-items: flex-end; gap: 28px; padding: 28px; }
  .art {
    flex: none;
    width: 184px;
    height: 184px;
    border-radius: 12px;
    overflow: hidden;
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.45);
  }
  .text { min-width: 0; }
  .has-art .text { color: #fff; }
  .kicker { margin: 0; font-size: 12.5px; font-weight: 600; letter-spacing: 0.02em; opacity: 0.8; }
  h1 {
    margin: 4px 0 0;
    font-size: clamp(34px, 5vw, 60px);
    font-weight: 750;
    letter-spacing: -0.045em;
    line-height: 1.02;
    text-transform: capitalize;
    overflow-wrap: anywhere;
  }
  .dis { margin: 8px 0 0; font-size: 14px; opacity: 0.8; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 16px 0 0; padding: 0; list-style: none; }
  .chips li {
    padding: 4px 10px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--text-2);
  }
  .chips b { color: var(--text); font-weight: 650; }
  .chips li.l b { color: var(--accent); }
  .has-art .chips li { background: rgb(255 255 255 / 0.12); border-color: rgb(255 255 255 / 0.16); color: rgb(255 255 255 / 0.85); }
  .has-art .chips b { color: #fff; }
  .has-art .chips li.l b { color: #93c5fd; }
  .status { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; margin: 14px 0 0; font-size: 13px; opacity: 0.85; }
  .status.live::before { content: ''; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); animation: pulse 1.4s ease-in-out infinite; }
  .has-art .status.live::before { background: #93c5fd; }
  .meta { font-size: 12px; opacity: 0.85; }
  .retry { display: inline-flex; align-items: center; gap: 4px; padding: 3px 9px; border: none; border-radius: 6px; background: var(--accent); color: var(--on-accent); font: inherit; font-size: 12.5px; font-weight: 600; cursor: pointer; }
  @keyframes pulse { 50% { opacity: 0.25; } }
  @keyframes fade { from { opacity: 0; } }

  @media (max-width: 640px) {
    .content { flex-direction: column; align-items: flex-start; gap: 18px; padding: 22px; }
    .art { width: 132px; height: 132px; }
  }
</style>
