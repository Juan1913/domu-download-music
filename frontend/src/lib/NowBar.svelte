<script lang="ts">
  import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon'
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon'
  import Queue from 'phosphor-svelte/lib/QueueIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import { downloads } from './downloads.svelte'
  import { bytes } from './format'
  import type { Job } from './types'

  let { onopen }: { onopen: () => void } = $props()

  /** The download "now playing": first running job, else the first queued one. */
  const current = $derived(downloads.jobs.find((j) => j.status === 'running') ?? downloads.jobs.find((j) => j.status === 'queued'))
  const queued = $derived(downloads.jobs.filter((j) => j.status === 'queued').length)
  const pct = $derived(current && current.bytes_total ? Math.min(100, (current.bytes_done / current.bytes_total) * 100) : 0)

  // When a job we saw running finishes, keep it on the bar for a while so the
  // folder can be opened right away.
  let seenActive = new Set<string>()
  let justDone = $state<Job | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined
  $effect(() => {
    for (const j of downloads.jobs) {
      if (j.status === 'running' || j.status === 'queued') seenActive.add(j.id)
      else if (j.status === 'done' && seenActive.has(j.id)) {
        seenActive.delete(j.id)
        justDone = j
        clearTimeout(timer)
        timer = setTimeout(() => (justDone = null), 20000)
      }
    }
  })
</script>

{#if !current && justDone}
  <div class="nowbar" role="status" aria-live="polite">
    <div class="who">
      <span class="icon done"><CheckCircle size={20} weight="fill" /></span>
      <span class="text">
        <strong title={justDone.name}>{justDone.name}</strong>
        <span>Descarga completada <span class="mono">{bytes(justDone.bytes_total)}</span></span>
      </span>
    </div>
    <span class="where mono" title={justDone.path}>{justDone.path}</span>
    <div class="actions">
      <button class="btn primary" onclick={() => justDone && downloads.open(justDone.id)}><FolderOpen size={16} /> Abrir carpeta</button>
      <button class="btn icon quiet" aria-label="Cerrar" onclick={() => (justDone = null)}><X size={16} /></button>
    </div>
  </div>
{:else if current}
  <div class="nowbar" role="status" aria-live="polite">
    <div class="who">
      <span class="icon"><DownloadSimple size={18} weight="bold" /></span>
      <span class="text">
        <strong title={current.name}>{current.name}</strong>
        <span>
          {current.status === 'queued' ? 'En cola' : 'Descargando'}
          {#if current.current_file}<span class="mono">{current.current_file}</span>{/if}
        </span>
      </span>
    </div>

    <div class="timeline">
      <span class="mono">{bytes(current.bytes_done)}</span>
      <div class="bar"><span style:width="{pct}%"></span><i style:left="{pct}%"></i></div>
      <span class="mono">{bytes(current.bytes_total)}</span>
    </div>

    <div class="actions">
      {#if queued}<span class="queued mono"><Queue size={15} /> {queued} en cola</span>{/if}
      <button class="btn quiet" onclick={onopen}>Ver descargas</button>
      <button class="btn icon quiet" title="Cancelar" aria-label="Cancelar descarga" onclick={() => downloads.remove(current.id)}>
        <X size={16} />
      </button>
    </div>
  </div>
{/if}

<style>
  .nowbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 20;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr);
    align-items: center;
    gap: 24px;
    height: 72px;
    padding: 0 24px;
    background: var(--sidebar);
    border-top: 1px solid var(--border);
  }
  .who { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .icon { flex: none; display: grid; place-items: center; width: 44px; height: 44px; border-radius: var(--r-sm); background: var(--accent-soft); color: var(--accent); }
  .text { display: flex; flex-direction: column; min-width: 0; font-size: 12px; color: var(--text-3); }
  .text strong { font-size: 13.5px; font-weight: 600; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .text .mono { margin-left: 6px; }
  .timeline { display: flex; align-items: center; gap: 12px; font-size: 11.5px; color: var(--text-3); }
  .bar { position: relative; flex: 1; height: 4px; border-radius: 99px; background: var(--surface-2); }
  .bar span { display: block; height: 100%; border-radius: inherit; background: var(--accent); transition: width 0.6s var(--ease); }
  .bar i { position: absolute; top: 50%; width: 12px; height: 12px; margin: -6px 0 0 -6px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); transition: left 0.6s var(--ease); }
  .actions { display: flex; justify-content: flex-end; align-items: center; gap: 4px; }
  .where { font-size: 12px; color: var(--text-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .queued { display: inline-flex; align-items: center; gap: 5px; margin-right: 8px; font-size: 12px; color: var(--text-3); }

  @media (max-width: 900px) {
    .nowbar { grid-template-columns: minmax(0, 1fr) auto; height: auto; padding: 10px 16px; gap: 8px 16px; }
    .timeline { grid-column: 1 / -1; grid-row: 2; }
    .queued, .actions .quiet:not(.icon) { display: none; }
  }
</style>
