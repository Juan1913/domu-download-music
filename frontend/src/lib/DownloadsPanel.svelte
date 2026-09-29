<script lang="ts">
  import { onMount } from 'svelte'
  import Check from 'phosphor-svelte/lib/CheckIcon'
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon'
  import Warning from 'phosphor-svelte/lib/WarningIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import ConfirmButton from './ConfirmButton.svelte'
  import Cover from './Cover.svelte'
  import { downloads, shortPath } from './downloads.svelte'
  import { bytes } from './format'
  import { picker } from './picker.svelte'
  import type { JobStatus } from './types'

  /** `limit` shows a compact list (side panel) with a link to the full view. */
  let { limit = 0, onmore }: { limit?: number; onmore?: () => void } = $props()

  onMount(() => {
    downloads.refresh()
  })

  const jobs = $derived(limit ? downloads.jobs.slice(0, limit) : downloads.jobs)

  const shortDir = $derived(shortPath(downloads.dir))

  async function changeDir() {
    const dir = await picker.choose(downloads.dir, 'Carpeta de descargas por defecto')
    if (dir) downloads.setDir(dir)
  }

  const statusText: Record<JobStatus, string> = {
    queued: 'En cola',
    running: 'Descargando',
    done: 'Completada',
    error: 'Error',
    cancelled: 'Cancelada',
  }

  const pct = (done: number, total: number) => (total ? Math.min(100, (done / total) * 100) : 0)
</script>

<section class="surface panel">
  <header>
    <h2>Descargas</h2>
    {#if downloads.active}<span class="active mono">{downloads.active} activas</span>{/if}
  </header>

  <div class="dest">
    <FolderOpen size={15} />
    <span class="mono" title={downloads.dir}>{shortDir || '…'}</span>
    <button onclick={changeDir}>Cambiar</button>
  </div>

  {#if downloads.jobs.length === 0}
    <div class="empty">
      <DownloadSimple size={20} />
      <p>Lo que descargues aparecerá aquí, con su progreso.</p>
    </div>
  {:else}
    <ul>
      {#each jobs as job (job.id)}
        <li class={job.status}>
          <div class="line">
            <span class="icon" class:art={!!job.cover}>
              {#if job.cover}<Cover id={job.cover} />
              {:else if job.status === 'done'}<Check size={14} weight="bold" />
              {:else if job.status === 'error' || job.status === 'cancelled'}<Warning size={14} weight="bold" />
              {:else}<DownloadSimple size={14} weight="bold" />{/if}
            </span>
            <strong title={job.name}>{job.name}</strong>
            {#if job.status === 'running' || job.status === 'queued'}
              <ConfirmButton class="icon quiet sm" label="Cancelar descarga" confirmLabel="¿Cancelar?" onconfirm={() => downloads.remove(job.id)}>
                <X size={14} />
              </ConfirmButton>
            {:else}
              <button class="btn icon quiet sm" title="Quitar de la lista" aria-label="Quitar de la lista" onclick={() => downloads.remove(job.id)}>
                <X size={14} />
              </button>
            {/if}
          </div>
          {#if job.status === 'running' || job.status === 'queued'}
            <div class="track"><span style:width="{pct(job.bytes_done, job.bytes_total)}%"></span></div>
          {/if}
          <div class="meta mono">
            <span>
              {statusText[job.status]}{job.files_total > 1 ? ` ${job.files_done}/${job.files_total}` : ''}
              {#if job.status === 'running' && job.current_file}<em>{job.current_file}</em>{/if}
            </span>
            <span>{bytes(job.bytes_done)} / {bytes(job.bytes_total)}</span>
          </div>
          {#if job.error}<p class="err small">{job.error}</p>{/if}
          {#if job.status === 'done'}
            <div class="done-row">
              <span class="path mono" title={job.path}>{job.path}</span>
              <button class="open" onclick={() => downloads.open(job.id)}><FolderOpen size={14} /> Abrir carpeta</button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    {#if limit && downloads.jobs.length > limit && onmore}
      <button class="more" onclick={onmore}>Ver las {downloads.jobs.length} descargas</button>
    {/if}
  {/if}
</section>

<style>
  .panel { padding: 14px 16px; }
  .more { margin-top: 12px; padding: 0; border: none; background: none; font: inherit; font-size: 12.5px; font-weight: 550; color: var(--accent); cursor: pointer; }
  header { display: flex; align-items: baseline; justify-content: space-between; margin-bottom: 10px; }
  h2 { margin: 0; font-size: 13px; font-weight: 600; }
  .active { font-size: 11.5px; color: var(--accent); }
  .empty { display: flex; align-items: center; gap: 10px; color: var(--text-3); font-size: 12.5px; }
  .empty p { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 14px; }
  li { min-width: 0; }
  .line { display: grid; grid-template-columns: 20px minmax(0, 1fr) auto; align-items: center; gap: 6px; }
  .icon { display: flex; color: var(--text-3); }
  .icon.art { width: 20px; height: 20px; border-radius: 4px; overflow: hidden; }
  .done .icon { color: var(--accent); }
  .error .icon, .cancelled .icon { color: var(--danger); }
  strong { font-size: 13px; font-weight: 550; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sm { width: 24px; height: 24px; }
  .track { height: 4px; margin: 6px 0 4px 26px; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
  .track span { display: block; height: 100%; background: var(--accent); border-radius: inherit; transition: width 0.6s var(--ease); }
  .meta { display: flex; justify-content: space-between; gap: 8px; margin-left: 26px; font-size: 11.5px; color: var(--text-3); }
  .meta em { font-style: normal; margin-left: 6px; }
  .err { color: var(--danger); font-size: 12.5px; margin: 0 0 8px; }
  .err.small { margin: 4px 0 0 26px; font-size: 12px; overflow-wrap: anywhere; }
  .done-row { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 4px 0 0 26px; }
  .path { min-width: 0; font-size: 11px; color: var(--text-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .open { flex: none; display: inline-flex; align-items: center; gap: 4px; padding: 0; border: none; background: none; font: inherit; font-size: 12px; font-weight: 550; color: var(--accent); cursor: pointer; }
  .open:hover { text-decoration: underline; text-underline-offset: 3px; }
  .dest { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; padding: 8px 10px; border-radius: var(--r-sm); background: var(--surface-2); font-size: 12px; color: var(--text-2); }
  .dest :global(svg) { flex: none; color: var(--accent); }
  .dest span { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dest button { flex: none; padding: 0; border: none; background: none; font: inherit; font-weight: 550; color: var(--accent); cursor: pointer; }
</style>
