<script lang="ts">
  import ArrowSquareOut from 'phosphor-svelte/lib/ArrowSquareOutIcon'
  import CaretDown from 'phosphor-svelte/lib/CaretDownIcon'
  import CloudCheck from 'phosphor-svelte/lib/CloudCheckIcon'
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon'
  import Magnet from 'phosphor-svelte/lib/MagnetIcon'
  import SealCheck from 'phosphor-svelte/lib/SealCheckIcon'
  import { probeQuality } from './api'
  import Cover from './Cover.svelte'
  import { downloads } from './downloads.svelte'
  import { picker } from './picker.svelte'
  import { bytes, domain, hostLabel, isVerifiedQuality, needsProbe, qualityDetail, qualityFormat, qualitySource } from './format'
  import type { SearchResult } from './types'

  /** `mirrors`: the same file (name and size) found on other hosts or pages. */
  let {
    result,
    index,
    coverId = null,
    mirrors = [],
  }: { result: SearchResult; index: number; coverId?: string | null; mirrors?: SearchResult[] } = $props()
  let expanded = $state(false)
  let probing = $state(false)
  let probeError = $state<string | null>(null)

  const q = $derived(result.quality)
  const busy = $derived(downloads.busyUrls.has(result.url))
  const isTorrent = $derived(result.host === 'torrent')
  const title = $derived(result.album || result.name)
  const subtitle = $derived(result.name && result.name !== result.album ? result.name : '')
  const canExpand = $derived(result.files.length > 0 || mirrors.length > 0)

  async function downloadTo() {
    const dest = await picker.choose(downloads.dir, `Descargar «${title}» en…`)
    if (dest) downloads.start(result.url, { name: title, dest, cover: coverId })
  }

  async function probe() {
    probing = true
    probeError = null
    try {
      const r = await probeQuality(result.url)
      result.quality = r.quality
      if (r.files) {
        result.files = r.files.slice(0, 80)
        result.file_count = r.files.length
        if (r.size) result.size = r.size
        expanded = true
      }
    } catch (e) {
      probeError = e instanceof Error ? e.message : String(e)
    } finally {
      probing = false
    }
  }
</script>

<div class="row" class:open={expanded}>
  <span class="num mono">{String(index).padStart(2, '0')}</span>
  <span class="thumb"><Cover id={coverId} /></span>
  <div class="main">
    <p class="title" title={title}>{title}</p>
    <p class="sub">
      <span class="quality {q.tier}" title={q.source !== 'none' ? `Calidad ${qualitySource(q)}` : 'Calidad sin determinar'}>
        <span class="fmt">
          {qualityFormat(q)}
          {#if isVerifiedQuality(q)}<SealCheck size={14} weight="fill" aria-label="verificada" />{/if}
        </span>
        {#if qualityDetail(q)}<span class="detail mono">{qualityDetail(q)}</span>{/if}
      </span>
      {#if subtitle}<span class="file" title={subtitle}>{subtitle}</span>{/if}
      {#if needsProbe(q, result.host)}
        <button
          class="probe"
          disabled={probing}
          onclick={probe}
          title={isTorrent
            ? 'Pide la lista de archivos a los pares, sin descargar nada (hasta 90 s)'
            : 'Descarga solo el primer tema (unos pocos MB) para leer su calidad real'}>
          {probing ? 'Analizando…' : isTorrent ? 'Ver contenido' : 'Ver kbps'}
        </button>
      {/if}
    </p>
    {#if probeError}<p class="error">{probeError}</p>{/if}
  </div>

  <div class="source">
    <span class="host">
      {#if isTorrent}<Magnet size={14} />{:else}<CloudCheck size={14} />{/if}
      {hostLabel[result.host]}
    </span>
    {#if isTorrent}
      <span class="meta mono" title="Pares que respondieron al conectar con ellos">
        {(result.seeders ?? 0) >= 5 ? '5+' : result.seeders} {result.seeders === 1 ? 'semilla' : 'semillas'}{result.leechers
          ? ` +${result.leechers}`
          : ''}
      </span>
    {:else if result.page_url}
      <a class="meta" href={result.page_url} target="_blank" rel="noreferrer noopener" title={result.page_title}>
        {domain(result.page_url)}
      </a>
    {/if}
    {#if mirrors.length}
      <button class="mirrors" onclick={() => (expanded = !expanded)} aria-expanded={expanded}>
        +{mirrors.length} {mirrors.length === 1 ? 'espejo' : 'espejos'}
      </button>
    {/if}
  </div>

  <div class="size mono">
    {bytes(result.size)}
    {#if result.file_count}<span>{result.file_count} arch.</span>{/if}
  </div>

  <div class="actions">
    <button class="btn soft" disabled={busy} onclick={() => downloads.start(result.url, { name: title, cover: coverId })}>
      <DownloadSimple size={15} weight="bold" />
      {busy ? 'En cola' : 'Descargar'}
    </button>
    <button class="btn icon quiet" disabled={busy} title="Descargar en otra carpeta…" aria-label="Descargar en otra carpeta" onclick={downloadTo}>
      <FolderOpen size={16} />
    </button>
    <a
      class="btn icon quiet"
      href={result.url}
      target="_blank"
      rel="noreferrer noopener"
      title={isTorrent ? 'Abrir en tu cliente de torrents' : 'Abrir el enlace original'}
      aria-label={isTorrent ? 'Abrir magnet' : 'Abrir enlace'}>
      {#if isTorrent}<Magnet size={16} />{:else}<ArrowSquareOut size={16} />{/if}
    </a>
    <button
      class="btn icon quiet toggle"
      disabled={!canExpand}
      onclick={() => (expanded = !expanded)}
      title={canExpand ? (expanded ? 'Ocultar detalles' : 'Ver archivos y espejos') : 'Sin más detalles'}
      aria-label="Ver detalles"
      aria-expanded={expanded}>
      <CaretDown size={16} />
    </button>
  </div>

  {#if expanded && mirrors.length}
    <ul class="mirror-list" aria-label="Otras fuentes del mismo archivo">
      {#each mirrors as m (m.id)}
        <li>
          <span class="host">{hostLabel[m.host]}</span>
          <span class="meta">
            {#if m.host === 'torrent'}{m.seeders} semillas{:else if m.page_url}{domain(m.page_url)}{/if}
          </span>
          <button class="btn soft sm" disabled={downloads.busyUrls.has(m.url)} onclick={() => downloads.start(m.url, { name: title, cover: coverId })}>
            <DownloadSimple size={14} weight="bold" /> Descargar
          </button>
          <a class="btn icon quiet sm" href={m.url} target="_blank" rel="noreferrer noopener" aria-label="Abrir enlace">
            <ArrowSquareOut size={15} />
          </a>
        </li>
      {/each}
    </ul>
  {/if}

  {#if expanded && result.files.length}
    <ol class="files">
      {#each result.files as f (f.name)}
        <li><span class="fname">{f.name}</span><span class="mono">{bytes(f.size)}</span></li>
      {/each}
      {#if result.file_count > result.files.length}
        <li class="more">y {result.file_count - result.files.length} archivos más</li>
      {/if}
    </ol>
  {/if}
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 28px 48px minmax(0, 1fr) 136px 76px auto;
    grid-template-areas: 'num thumb main source size actions' '. . mirrors mirrors mirrors mirrors' '. . files files files files';
    align-items: center;
    column-gap: 16px;
    padding: 10px 12px;
    border-radius: var(--r-md);
    transition: background 0.15s;
  }
  .row:hover { background: var(--surface-2); }
  .num { grid-area: num; font-size: 12.5px; color: var(--text-3); text-align: right; }
  .row:hover .num { color: var(--accent); }
  .thumb { grid-area: thumb; width: 48px; height: 48px; border-radius: 10px; overflow: hidden; }
  .main { grid-area: main; }
  .source { grid-area: source; }
  .size { grid-area: size; }
  .actions { grid-area: actions; }
  .files { grid-area: files; margin-top: 10px; }
  .mirror-list { grid-area: mirrors; margin: 10px 0 0; padding: 4px; list-style: none; border: 1px solid var(--border); border-radius: var(--r-sm); background: var(--bg); }
  .mirror-list li { display: grid; grid-template-columns: 110px minmax(0, 1fr) auto auto; align-items: center; gap: 12px; padding: 4px 8px; font-size: 12.5px; }
  .mirror-list .meta { color: var(--text-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sm { height: 28px; font-size: 12px; }
  .icon.sm { width: 28px; }
  .mirrors { width: fit-content; margin-top: 2px; padding: 0; border: none; background: none; font: inherit; font-size: 12px; font-weight: 550; color: var(--accent); cursor: pointer; }
  .mirrors:hover { text-decoration: underline; text-underline-offset: 3px; }

  .quality { flex: none; display: inline-flex; align-items: center; gap: 6px; }
  .fmt {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    width: fit-content;
    padding: 1px 7px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.01em;
    background: var(--surface-2);
    color: var(--text-2);
    border: 1px solid var(--border);
  }
  .lossless .fmt { background: var(--accent-soft); color: var(--accent); border-color: transparent; }
  .unknown .fmt { background: transparent; border-style: dashed; color: var(--text-3); }
  .detail { font-size: 11.5px; color: var(--text-2); white-space: nowrap; }

  .main { min-width: 0; }
  .title { margin: 0; font-weight: 550; font-size: 14px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { margin: 4px 0 0; display: flex; align-items: center; gap: 10px; min-width: 0; font-size: 12.5px; color: var(--text-3); }
  .file { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .probe {
    flex: none;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    font-weight: 550;
    color: var(--accent);
    cursor: pointer;
  }
  .probe:hover:not(:disabled) { text-decoration: underline; text-underline-offset: 3px; }
  .probe:disabled { color: var(--text-3); cursor: default; }
  .error { margin: 4px 0 0; font-size: 12px; color: var(--danger); }

  .source { display: flex; flex-direction: column; gap: 1px; min-width: 0; font-size: 12.5px; }
  .host { display: inline-flex; align-items: center; gap: 5px; font-weight: 550; color: var(--text); }
  .host :global(svg) { color: var(--text-3); }
  .meta { color: var(--text-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-decoration: none; }
  a.meta:hover { color: var(--text); text-decoration: underline; text-underline-offset: 3px; }

  .size { display: flex; flex-direction: column; font-size: 12.5px; color: var(--text-2); text-align: right; }
  .size span { font-size: 11.5px; color: var(--text-3); }

  .actions { display: flex; align-items: center; gap: 2px; }
  .actions .soft { margin-right: 4px; }
  .toggle :global(svg) { transition: transform 0.2s var(--ease); }
  .open .toggle :global(svg) { transform: rotate(180deg); }

  .files {
    margin: 0;
    padding: 8px 12px;
    list-style: none;
    max-height: 280px;
    overflow: auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: 12.5px;
    counter-reset: f;
  }
  .files li { display: flex; justify-content: space-between; gap: 16px; padding: 3px 0; color: var(--text-3); }
  .fname { color: var(--text-2); overflow-wrap: anywhere; }
  .files .more { font-style: italic; }

  @media (max-width: 900px) {
    .row {
      grid-template-columns: 48px minmax(0, 1fr) auto;
      grid-template-areas: 'thumb main main' 'source source size' 'actions actions actions' 'mirrors mirrors mirrors' 'files files files';
      row-gap: 6px;
    }
    .num { display: none; }
    .source { flex-direction: row; gap: 10px; }
    .actions .soft { flex: 1; }
  }
</style>
