<script lang="ts">
  import { type AlbumGroup, type AlbumStats, groupOf } from './albumStats'
  import Cover from './Cover.svelte'
  import type { Album } from './types'

  /** `filtering`: stats are already narrowed by the filter bar. */
  let {
    albums,
    stats,
    filtering = false,
    onopen,
  }: { albums: Album[]; stats: Map<string, AlbumStats>; filtering?: boolean; onopen: (a: Album) => void } = $props()

  const groupLabel: Record<AlbumGroup, string> = { studio: 'Estudio', live: 'Directos', compilation: 'Recopilatorios' }
  let group = $state<AlbumGroup>('studio')
  let showMissing = $state(false)

  const groups = $derived(
    (['studio', 'live', 'compilation'] as AlbumGroup[])
      .map((g) => ({ g, n: albums.filter((a) => groupOf(a) === g).length }))
      .filter((x) => x.n > 0),
  )
  const inGroup = $derived(albums.filter((a) => groupOf(a) === group))
  const found = $derived(inGroup.filter((a) => stats.has(a.title)))
  const missing = $derived(inGroup.filter((a) => !stats.has(a.title)))
</script>

<section class="albums">
  <header>
    <h2>Discografía</h2>
    <div class="segmented" role="tablist" aria-label="Tipo de disco">
      {#each groups as { g, n } (g)}
        <button role="tab" aria-selected={group === g} class:on={group === g} onclick={() => (group = g)}>
          {groupLabel[g]} <span class="mono">{n}</span>
        </button>
      {/each}
    </div>
  </header>

  {#if found.length}
    <div class="grid">
      {#each found as a (a.id || a.title)}
        {@const s = stats.get(a.title)!}
        <button class="card" onclick={() => onopen(a)} title="Ver los enlaces de «{a.title}»">
          <span class="art"><Cover id={a.id} url={a.cover_url} /></span>
          <span class="title">{a.title}</span>
          <span class="meta">
            <span class="mono">{a.year ?? '----'}</span>
            <span class="badges mono">
              {#if s.lossless}<b>{s.lossless} FLAC</b>{/if}
              {#if s.lossy}<i>{s.lossy} MP3</i>{/if}
              {#if !s.lossless && !s.lossy}<i>{s.total} enl.</i>{/if}
            </span>
          </span>
        </button>
      {/each}
    </div>
  {:else}
    <p class="none">
      {filtering ? 'Ningún disco de este tipo tiene enlaces con estos filtros.' : 'Todavía no hay enlaces para ningún disco de este tipo.'}
    </p>
  {/if}

  {#if missing.length}
    <div class="missing">
      <button class="toggle" onclick={() => (showMissing = !showMissing)} aria-expanded={showMissing}>
        {showMissing ? 'Ocultar' : 'Ver'} los {missing.length} discos sin enlaces{filtering ? ' con estos filtros' : ''}
      </button>
      {#if showMissing}
        <ul>
          {#each missing as a (a.id || a.title)}
            <li><span class="mono">{a.year ?? '----'}</span> {a.title}</li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</section>

<style>
  .albums { margin-bottom: 32px; }
  header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 16px; }
  h2 { margin: 0; font-size: 20px; font-weight: 700; letter-spacing: -0.02em; }
  .segmented { display: inline-flex; padding: 2px; gap: 2px; border-radius: var(--r-sm); background: var(--surface-2); border: 1px solid var(--border); }
  .segmented button { border: none; background: none; font: inherit; font-size: 12.5px; font-weight: 500; color: var(--text-2); padding: 5px 11px; border-radius: 6px; cursor: pointer; }
  .segmented button span { color: var(--text-3); margin-left: 3px; font-size: 11.5px; }
  .segmented button.on { background: var(--surface); color: var(--text); box-shadow: var(--shadow); }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 22px 18px; }
  .card { display: flex; flex-direction: column; gap: 4px; padding: 10px; margin: -10px; border: none; border-radius: var(--r-md); background: none; font: inherit; color: var(--text); text-align: left; cursor: pointer; transition: background 0.2s; }
  .card:hover { background: var(--surface); }
  .card:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  .art { display: block; aspect-ratio: 1; border-radius: 10px; overflow: hidden; margin-bottom: 8px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.25); transition: transform 0.3s var(--ease); }
  .card:hover .art { transform: translateY(-4px); }
  .title { font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta { display: flex; justify-content: space-between; align-items: center; gap: 8px; font-size: 12px; color: var(--text-3); }
  .badges { display: flex; gap: 6px; }
  .badges b { color: var(--accent); font-weight: 650; }
  .badges i { font-style: normal; }
  .none { color: var(--text-3); font-size: 13.5px; margin: 0; }

  .missing { margin-top: 22px; }
  .toggle { padding: 0; border: none; background: none; font: inherit; font-size: 13px; font-weight: 550; color: var(--text-2); cursor: pointer; }
  .toggle:hover { color: var(--text); text-decoration: underline; text-underline-offset: 3px; }
  .missing ul { display: flex; flex-wrap: wrap; gap: 6px; margin: 10px 0 0; padding: 0; list-style: none; }
  .missing li { padding: 4px 10px; border-radius: 99px; border: 1px dashed var(--border-strong); font-size: 12.5px; color: var(--text-3); }
  .missing li span { margin-right: 4px; }
  @media (max-width: 640px) { .grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 18px 14px; } }
</style>
