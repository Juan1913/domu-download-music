<script lang="ts">
  import { onMount } from 'svelte'
  import ArrowClockwise from 'phosphor-svelte/lib/ArrowClockwiseIcon'
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon'
  import MagnifyingGlass from 'phosphor-svelte/lib/MagnifyingGlassIcon'
  import WarningCircle from 'phosphor-svelte/lib/WarningCircleIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import ConfirmButton from './ConfirmButton.svelte'
  import Cover from './Cover.svelte'
  import { downloads, isActive, shortPath } from './downloads.svelte'
  import { ago, bytes, duration, speed } from './format'
  import { picker } from './picker.svelte'

  let { onsearch }: { onsearch: () => void } = $props()

  onMount(() => {
    downloads.refresh()
  })

  const active = $derived(downloads.jobs.filter(isActive))
  const done = $derived(downloads.jobs.filter((j) => j.status === 'done'))
  const failed = $derived(downloads.jobs.filter((j) => j.status === 'error' || j.status === 'cancelled'))
  const totalDone = $derived(done.reduce((n, j) => n + j.bytes_total, 0))
  const totalSpeed = $derived(Object.values(downloads.rates).reduce((n, r) => n + r.bps, 0))

  const pct = (d: number, t: number) => (t ? Math.min(100, (d / t) * 100) : 0)

  async function changeDir() {
    const dir = await picker.choose(downloads.dir, 'Carpeta de descargas por defecto')
    if (dir) downloads.setDir(dir)
  }
</script>

<section class="downloads">
  <header class="top">
    <h1>Descargas</h1>
    <div class="dest">
      <FolderOpen size={16} weight="fill" />
      <span class="mono" title={downloads.dir}>{shortPath(downloads.dir) || '…'}</span>
      <button class="btn" onclick={() => downloads.openDir()}>Abrir carpeta</button>
      <button class="btn quiet" onclick={changeDir}>Cambiar</button>
    </div>
  </header>

  {#if downloads.jobs.length === 0}
    <div class="empty surface">
      <span class="empty-icon"><DownloadSimple size={30} /></span>
      <h2>Aún no has descargado nada</h2>
      <p>Busca un grupo y pulsa «Descargar» en cualquier disco. Aquí verás el progreso y el historial.</p>
      <button class="btn primary" onclick={onsearch}><MagnifyingGlass size={16} /> Buscar música</button>
    </div>
  {:else}
    <dl class="summary surface">
      <div><dt>En curso</dt><dd class="mono">{active.length}</dd></div>
      <div><dt>Completadas</dt><dd class="mono">{done.length}</dd></div>
      <div><dt>Descargado</dt><dd class="mono">{bytes(totalDone)}</dd></div>
      <div><dt>Velocidad</dt><dd class="mono" class:live={totalSpeed > 0}>{totalSpeed > 0 ? speed(totalSpeed) : '-'}</dd></div>
    </dl>

    {#if active.length}
      <section>
        <h2>En curso</h2>
        <div class="active">
          {#each active as job (job.id)}
            {@const rate = downloads.rates[job.id]}
            {@const p = pct(job.bytes_done, job.bytes_total)}
            <article class="surface card">
              <span class="art"><Cover id={job.cover} /></span>
              <div class="info">
                <div class="line">
                  <strong title={job.name}>{job.name}</strong>
                  <span class="pct mono">{job.bytes_total ? `${Math.floor(p)}%` : ''}</span>
                </div>
                <div class="bar" role="progressbar" aria-valuenow={Math.floor(p)} aria-valuemin={0} aria-valuemax={100} aria-label="Progreso de {job.name}">
                  <span style:width="{p}%"></span>
                </div>
                <p class="meta mono">
                  {#if job.status === 'queued'}
                    En cola
                  {:else if !job.bytes_total}
                    {job.current_file || 'Preparando…'}
                  {:else}
                    {bytes(job.bytes_done)} de {bytes(job.bytes_total)}
                    {#if rate}<span>{speed(rate.bps)}</span>{/if}
                    {#if rate?.eta}<span>quedan {duration(rate.eta)}</span>{/if}
                    {#if job.files_total > 1}<span>{job.files_done}/{job.files_total} archivos</span>{/if}
                  {/if}
                </p>
              </div>
              <ConfirmButton class="icon quiet" label="Cancelar descarga" confirmLabel="¿Cancelar?" onconfirm={() => downloads.remove(job.id)}>
                <X size={16} />
              </ConfirmButton>
            </article>
          {/each}
        </div>
      </section>
    {/if}

    {#if failed.length}
      <section>
        <h2>Con problemas <span class="count mono">{failed.length}</span></h2>
        <ul class="rows surface">
          {#each failed as job (job.id)}
            <li>
              <span class="thumb warn"><WarningCircle size={20} weight="fill" /></span>
              <div class="info">
                <strong title={job.name}>{job.name}</strong>
                <span class="sub">{job.status === 'cancelled' ? 'Cancelada' : (job.error ?? 'Error desconocido')}</span>
              </div>
              <button class="btn soft" onclick={() => downloads.retry(job)}><ArrowClockwise size={15} /> Reintentar</button>
              <button class="btn icon quiet" aria-label="Quitar de la lista" title="Quitar de la lista" onclick={() => downloads.remove(job.id)}><X size={16} /></button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if done.length}
      <section>
        <div class="section-head">
          <h2>Completadas <span class="count mono">{done.length}</span></h2>
          <ConfirmButton class="quiet" label="Quitar las descargas terminadas de la lista (los archivos no se borran)" confirmLabel="¿Limpiar la lista?" onconfirm={() => downloads.clear()}>
            Limpiar lista
          </ConfirmButton>
        </div>
        <ul class="rows surface">
          {#each done as job (job.id)}
            <li>
              <span class="thumb"><Cover id={job.cover} /></span>
              <div class="info">
                <strong title={job.name}>{job.name}</strong>
                <span class="sub mono" title={job.path}>
                  {bytes(job.bytes_total)}
                  {#if job.finished_at}<span>{ago(job.finished_at)}</span>{/if}
                  <span>{shortPath(job.path || job.dest)}</span>
                </span>
              </div>
              <button class="btn soft" onclick={() => downloads.open(job.id)}><FolderOpen size={15} /> Abrir carpeta</button>
              <button class="btn icon quiet" aria-label="Quitar de la lista" title="Quitar de la lista (el archivo no se borra)" onclick={() => downloads.remove(job.id)}><X size={16} /></button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
</section>

<style>
  .downloads { max-width: 960px; padding-top: 24px; }
  .top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 14px; margin-bottom: 20px; }
  h1 { margin: 0; font-size: clamp(28px, 3.4vw, 40px); font-weight: 750; letter-spacing: -0.04em; }
  .dest { display: flex; align-items: center; gap: 8px; padding: 4px 4px 4px 12px; border-radius: 999px; background: var(--surface); border: 1px solid var(--border); }
  .dest :global(svg) { color: var(--accent); flex: none; }
  .dest span { font-size: 12.5px; color: var(--text-2); margin-right: 4px; max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dest .btn { height: 30px; border-radius: 999px; }

  .summary { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); margin: 0 0 28px; }
  .summary div { padding: 16px 20px; }
  .summary div + div { border-left: 1px solid var(--border); }
  dt { font-size: 12px; color: var(--text-3); }
  dd { margin: 4px 0 0; font-size: 22px; font-weight: 650; letter-spacing: -0.02em; }
  dd.live { color: var(--accent); }

  section > h2, .section-head h2 { display: flex; align-items: center; gap: 10px; margin: 0 0 12px; font-size: 18px; font-weight: 700; letter-spacing: -0.02em; }
  section + section, .summary + section { margin-top: 0; }
  section section { margin-bottom: 28px; }
  .section-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  .section-head h2 { margin-bottom: 12px; }
  .count { font-size: 13px; font-weight: 500; color: var(--text-3); }

  .active { display: flex; flex-direction: column; gap: 10px; }
  .card { display: grid; grid-template-columns: 76px minmax(0, 1fr) auto; align-items: center; gap: 18px; padding: 14px 16px; }
  .art { width: 76px; height: 76px; border-radius: 10px; overflow: hidden; box-shadow: 0 8px 22px rgb(0 0 0 / 0.25); }
  .info { min-width: 0; }
  .line { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
  .line strong { font-size: 15px; font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pct { font-size: 20px; font-weight: 650; color: var(--accent); }
  .bar { height: 6px; margin: 10px 0 8px; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
  .bar span { display: block; height: 100%; border-radius: inherit; background: linear-gradient(90deg, var(--accent), var(--accent-strong)); transition: width 0.8s var(--ease); }
  .meta { display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 0; font-size: 12px; color: var(--text-3); }

  .rows { list-style: none; margin: 0; padding: 4px; }
  .rows li { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto auto; align-items: center; gap: 14px; padding: 8px 10px; border-radius: var(--r-sm); }
  .rows li:hover { background: var(--surface-2); }
  .rows li + li { border-top: 1px solid var(--border); }
  .thumb { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 8px; overflow: hidden; }
  .thumb.warn { background: var(--danger-soft); color: var(--danger); }
  .rows .info { display: flex; flex-direction: column; gap: 2px; }
  .rows strong { font-size: 13.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { display: flex; flex-wrap: wrap; gap: 2px 12px; font-size: 12px; color: var(--text-3); overflow-wrap: anywhere; }

  .empty { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; padding: 40px; }
  .empty-icon { display: grid; place-items: center; width: 60px; height: 60px; border-radius: 16px; background: var(--accent-soft); color: var(--accent); }
  .empty h2 { margin: 6px 0 0; font-size: 20px; font-weight: 700; }
  .empty p { margin: 0 0 8px; max-width: 48ch; font-size: 14px; color: var(--text-2); line-height: 1.55; }

  @media (max-width: 760px) {
    .summary { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .summary div:nth-child(3) { border-left: none; }
    .summary div:nth-child(n + 3) { border-top: 1px solid var(--border); }
    .card { grid-template-columns: 56px minmax(0, 1fr) auto; gap: 12px; }
    .art { width: 56px; height: 56px; }
    .rows li { grid-template-columns: 44px minmax(0, 1fr) auto; }
    .rows li .soft { grid-column: 2 / -1; justify-self: start; }
  }
</style>
