<script lang="ts">
  import CaretLeft from 'phosphor-svelte/lib/CaretLeftIcon'
  import CaretRight from 'phosphor-svelte/lib/CaretRightIcon'
  import Cover from './Cover.svelte'
  import type { Album, Discography, SearchResult } from './types'

  let {
    discography,
    results,
    selected = $bindable(),
  }: { discography: Discography; results: SearchResult[]; selected: string | null } = $props()

  type Group = 'studio' | 'live' | 'compilation'
  const groupOf = (a: Album): Group => (a.kind === 'Live' ? 'live' : a.kind === 'Compilation' ? 'compilation' : 'studio')
  const groupLabel: Record<Group, string> = { studio: 'Estudio', live: 'Directos', compilation: 'Recopilatorios' }

  let group = $state<Group>('studio')
  let onlyFound = $state(false)
  let track = $state<HTMLDivElement>()

  const stats = $derived.by(() => {
    const m = new Map<string, { lossless: number; lossy: number; total: number }>()
    for (const r of results) {
      if (!r.album_match) continue
      const s = m.get(r.album_match) ?? { lossless: 0, lossy: 0, total: 0 }
      s.total++
      if (r.quality.tier === 'lossless') s.lossless++
      else if (r.quality.tier === 'lossy') s.lossy++
      m.set(r.album_match, s)
    }
    return m
  })
  const found = $derived(discography.albums.filter((a) => stats.has(a.title)).length)
  const groups = $derived(
    (['studio', 'live', 'compilation'] as Group[])
      .map((g) => ({ g, n: discography.albums.filter((a) => groupOf(a) === g).length }))
      .filter((x) => x.n > 0),
  )
  // Albums with links first, then the rest, each chronologically.
  const shown = $derived(
    discography.albums
      .filter((a) => groupOf(a) === group && (!onlyFound || stats.has(a.title)))
      .sort((a, b) => Number(stats.has(b.title)) - Number(stats.has(a.title)) || (a.year ?? 9999) - (b.year ?? 9999)),
  )

  function scroll(dir: 1 | -1) {
    track?.scrollBy({ left: dir * track.clientWidth * 0.8, behavior: 'smooth' })
  }
</script>

<section class="disco">
  <header>
    <div>
      <h2>Discografía</h2>
      <p class="mono"><b>{found}</b> de {discography.albums.length} discos con enlaces</p>
    </div>
    <div class="controls">
      <div class="segmented" role="tablist">
        {#each groups as { g, n } (g)}
          <button role="tab" aria-selected={group === g} class:on={group === g} onclick={() => (group = g)}>
            {groupLabel[g]} <span class="mono">{n}</span>
          </button>
        {/each}
      </div>
      <label class="check"><input type="checkbox" bind:checked={onlyFound} /> Solo con enlaces</label>
      <button class="btn icon" aria-label="Anteriores" onclick={() => scroll(-1)}><CaretLeft size={16} /></button>
      <button class="btn icon" aria-label="Siguientes" onclick={() => scroll(1)}><CaretRight size={16} /></button>
    </div>
  </header>

  <div class="track" bind:this={track}>
    {#each shown as a (a.id || a.title)}
      {@const s = stats.get(a.title)}
      <button
        class="album"
        class:missing={!s}
        class:sel={selected === a.title}
        disabled={!s}
        title={s ? `Ver solo «${a.title}»` : 'No se encontró ningún enlace válido para este disco'}
        onclick={() => (selected = selected === a.title ? null : a.title)}>
        <span class="art"><Cover id={a.id} /></span>
        <span class="title">{a.title}</span>
        <span class="meta">
          <span class="mono">{a.year ?? '----'}</span>
          {#if s}
            <span class="counts mono">
              {#if s.lossless}<b>{s.lossless} FLAC</b>{/if}
              {#if s.lossy}<span>{s.lossy} MP3</span>{/if}
            </span>
          {:else}
            <span>sin enlaces</span>
          {/if}
        </span>
      </button>
    {:else}
      <p class="none">Ningún disco de este tipo tiene enlaces todavía.</p>
    {/each}
  </div>
</section>

<style>
  .disco { margin-bottom: 28px; }
  header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: 12px; margin-bottom: 14px; }
  h2 { margin: 0; font-size: 18px; font-weight: 650; letter-spacing: -0.01em; }
  header p { margin: 2px 0 0; font-size: 12.5px; color: var(--text-3); }
  header b { color: var(--accent); font-weight: 600; }
  .controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .segmented { display: inline-flex; padding: 2px; gap: 2px; border-radius: var(--r-sm); background: var(--surface-2); border: 1px solid var(--border); }
  .segmented button { border: none; background: none; font: inherit; font-size: 12.5px; font-weight: 500; color: var(--text-2); padding: 4px 10px; border-radius: 6px; cursor: pointer; }
  .segmented button span { color: var(--text-3); margin-left: 3px; font-size: 11.5px; }
  .segmented button.on { background: var(--surface); color: var(--text); box-shadow: var(--shadow); }
  .check { display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-2); cursor: pointer; margin-right: 4px; }
  .check input { accent-color: var(--accent); margin: 0; }

  .track {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 164px;
    gap: 16px;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    padding-bottom: 8px;
    scrollbar-width: thin;
    scrollbar-color: var(--border-strong) transparent;
  }
  .album {
    scroll-snap-align: start;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .art {
    display: block;
    aspect-ratio: 1;
    border-radius: var(--r-md);
    overflow: hidden;
    margin-bottom: 6px;
    outline: 2px solid transparent;
    outline-offset: 2px;
    transition: transform 0.25s var(--ease), outline-color 0.15s;
  }
  .album:hover:not(:disabled) .art { transform: translateY(-3px); }
  .album.sel .art { outline-color: var(--accent); }
  .album:focus-visible { outline: none; }
  .album:focus-visible .art { outline-color: var(--accent-ring); }
  .album:disabled { cursor: default; }
  .missing .art { filter: grayscale(1) brightness(0.7); opacity: 0.55; }
  .title { font-size: 13.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .missing .title { color: var(--text-3); font-weight: 500; }
  .meta { display: flex; justify-content: space-between; gap: 8px; font-size: 12px; color: var(--text-3); }
  .counts { display: flex; gap: 6px; }
  .counts b { color: var(--accent); font-weight: 600; }
  .none { color: var(--text-3); font-size: 13px; }
</style>
