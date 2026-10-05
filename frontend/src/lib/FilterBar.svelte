<script lang="ts">
  import SealCheck from 'phosphor-svelte/lib/SealCheckIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import { filters, formatOf, levels } from './filters.svelte'
  import { hostLabel } from './format'
  import type { Sort } from './rank'
  import type { Host, SearchResult } from './types'

  /** `scope`: the results the options and counts are drawn from. */
  let {
    scope,
    shown,
    sort = $bindable(),
    showSort = true,
  }: { scope: SearchResult[]; shown: number; sort: Sort; showSort?: boolean } = $props()

  // Lossless formats first, then lossy, unknown last; most common first within each.
  const order = ['FLAC', 'ALAC', 'WAV', 'APE', 'AIFF', 'DSD', 'WavPack', 'MP3', 'AAC', 'OGG', 'OPUS', 'WMA', '?']
  const formats = $derived.by(() => {
    const counts = new Map<string, number>()
    for (const r of scope) counts.set(formatOf(r.quality), (counts.get(formatOf(r.quality)) ?? 0) + 1)
    const rank = (f: string) => (order.includes(f) ? order.indexOf(f) : order.length - 1.5)
    return [...counts].sort((a, b) => rank(a[0]) - rank(b[0]) || b[1] - a[1])
  })
  const hosts = $derived.by(() => {
    const counts = new Map<Host, number>()
    for (const r of scope) counts.set(r.host, (counts.get(r.host) ?? 0) + 1)
    return [...counts]
  })
</script>

<div class="filters" role="group" aria-label="Filtros">
  <div class="row">
    <span class="label">Formato</span>
    {#each formats as [f, n] (f)}
      <button class="chip" class:on={filters.formats.has(f)} aria-pressed={filters.formats.has(f)} onclick={() => filters.toggleFormat(f)}>
        {f === '?' ? 'Sin determinar' : f} <span class="mono">{n}</span>
      </button>
    {/each}
  </div>

  <div class="row">
    <label class="select">
      <span class="label">Calidad</span>
      <select bind:value={filters.minLevel} aria-label="Calidad mínima">
        {#each levels as l (l.id)}<option value={l.id}>{l.label}</option>{/each}
      </select>
    </label>

    <label class="check" title="Oculta lo que solo está estimado por el nombre, la página o el tamaño">
      <input type="checkbox" bind:checked={filters.verifiedOnly} />
      <SealCheck size={15} weight="fill" /> Solo calidad verificada
    </label>

    {#if hosts.length > 1}
      <span class="sep" aria-hidden="true"></span>
      <span class="label">Fuente</span>
      {#each hosts as [h, n] (h)}
        <button class="chip" class:on={filters.hosts.has(h)} aria-pressed={filters.hosts.has(h)} onclick={() => filters.toggleHost(h)}>
          {hostLabel[h]} <span class="mono">{n}</span>
        </button>
      {/each}
    {/if}

    <span class="spacer"></span>
    {#if filters.active}
      <span class="shown mono">{shown} de {scope.length}</span>
      <button class="clear" onclick={() => filters.reset()}><X size={13} /> Quitar filtros ({filters.active})</button>
    {/if}
    {#if showSort}
      <select bind:value={sort} aria-label="Ordenar resultados">
        <option value="quality">Mejor calidad</option>
        <option value="relevance">Relevancia</option>
        <option value="size">Tamaño</option>
      </select>
    {/if}
  </div>
</div>

<style>
  .filters {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 18px;
    padding: 12px 14px;
    border-radius: var(--r-md);
    background: var(--surface);
    border: 1px solid var(--border);
  }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; }
  .label { font-size: 12px; font-weight: 600; color: var(--text-3); margin-right: 2px; }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: 99px;
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-2);
    font: inherit;
    font-size: 12.5px;
    font-weight: 550;
    cursor: pointer;
    transition: border-color 0.15s, color 0.15s, background 0.15s;
  }
  .chip span { font-size: 11.5px; font-weight: 500; opacity: 0.7; }
  .chip:hover { border-color: var(--border-strong); color: var(--text); }
  .chip.on { border-color: var(--accent); color: var(--on-accent); background: var(--accent); }
  .chip.on span { opacity: 0.85; }
  .select { display: inline-flex; align-items: center; gap: 8px; }
  select { height: 30px; padding: 0 8px; font-size: 12.5px; }
  .check { display: inline-flex; align-items: center; gap: 6px; margin-left: 6px; font-size: 12.5px; color: var(--text-2); cursor: pointer; }
  .check input { accent-color: var(--accent); margin: 0; }
  .check :global(svg) { color: var(--accent); }
  .sep { width: 1px; height: 20px; margin: 0 6px; background: var(--border); }
  .spacer { flex: 1; }
  .shown { font-size: 12px; color: var(--text-3); }
  .clear { display: inline-flex; align-items: center; gap: 4px; height: 30px; padding: 0 10px; border: none; border-radius: var(--r-sm); background: var(--accent-soft); color: var(--accent); font: inherit; font-size: 12.5px; font-weight: 600; cursor: pointer; }
  .clear:hover { background: var(--accent); color: var(--on-accent); }
  @media (max-width: 760px) {
    .sep, .spacer { display: none; }
    .check { margin-left: 0; }
  }
</style>
