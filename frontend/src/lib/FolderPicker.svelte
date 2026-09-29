<script lang="ts">
  import ArrowUp from 'phosphor-svelte/lib/ArrowUpIcon'
  import Folder from 'phosphor-svelte/lib/FolderIcon'
  import FolderPlus from 'phosphor-svelte/lib/FolderPlusIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import { listDirs, makeDir } from './api'
  import { picker } from './picker.svelte'
  import type { DirListing } from './types'

  let dialog = $state<HTMLDialogElement>()
  let listing = $state<DirListing | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)
  let newName = $state('')
  let creating = $state(false)

  async function go(path?: string) {
    loading = true
    error = null
    try {
      listing = await listDirs(path)
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      loading = false
    }
  }

  $effect(() => {
    if (picker.open) {
      dialog?.showModal()
      creating = false
      newName = ''
      go(picker.start || undefined)
    } else if (dialog?.open) {
      dialog.close()
    }
  })

  async function create(e: SubmitEvent) {
    e.preventDefault()
    if (!listing || !newName.trim()) return
    try {
      const { path } = await makeDir(listing.path, newName)
      creating = false
      newName = ''
      await go(path)
    } catch (err) {
      error = err instanceof Error ? err.message : String(err)
    }
  }

  const crumbs = $derived.by(() => {
    if (!listing) return []
    const parts = listing.path.split('/').filter(Boolean)
    return parts.map((name, i) => ({ name, path: '/' + parts.slice(0, i + 1).join('/') }))
  })
</script>

<dialog bind:this={dialog} onclose={() => picker.open && picker.finish(null)} aria-labelledby="picker-title">
  <header>
    <h2 id="picker-title">{picker.title || 'Elegir carpeta'}</h2>
    <button class="btn icon quiet" aria-label="Cerrar" onclick={() => picker.finish(null)}><X size={16} /></button>
  </header>

  {#if listing}
    <div class="shortcuts">
      {#each listing.shortcuts as s (s.path)}
        <button class="chip" class:on={listing.path === s.path} onclick={() => go(s.path)}>{s.label}</button>
      {/each}
    </div>

    <nav class="crumbs" aria-label="Ruta">
      <button class="btn icon quiet" disabled={!listing.parent} aria-label="Carpeta superior" onclick={() => go(listing?.parent ?? undefined)}>
        <ArrowUp size={15} />
      </button>
      <div class="trail mono">
        <button onclick={() => go('/')}>/</button>
        {#each crumbs as c (c.path)}
          <button onclick={() => go(c.path)}>{c.name}</button><span>/</span>
        {/each}
      </div>
    </nav>

    <ul class="dirs" class:loading>
      {#each listing.dirs as d (d)}
        <li>
          <button onclick={() => go(`${listing!.path.replace(/\/$/, '')}/${d}`)}>
            <Folder size={17} weight="fill" />
            <span>{d}</span>
          </button>
        </li>
      {:else}
        <li class="none">Esta carpeta no tiene subcarpetas.</li>
      {/each}
    </ul>
  {/if}

  {#if error}<p class="err">{error}</p>{/if}

  <footer>
    {#if creating}
      <form class="new" onsubmit={create}>
        <input bind:value={newName} placeholder="Nombre de la carpeta" aria-label="Nombre de la nueva carpeta" />
        <button class="btn" disabled={!newName.trim()}>Crear</button>
        <button type="button" class="btn quiet" onclick={() => (creating = false)}>Cancelar</button>
      </form>
    {:else}
      <button class="btn quiet" onclick={() => (creating = true)}><FolderPlus size={16} /> Nueva carpeta</button>
      <span class="spacer"></span>
      <button class="btn" onclick={() => picker.finish(null)}>Cancelar</button>
      <button class="btn primary" disabled={!listing} onclick={() => listing && picker.finish(listing.path)}>Elegir esta carpeta</button>
    {/if}
  </footer>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
    max-height: min(640px, calc(100dvh - 48px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.35);
  }
  dialog[open] { display: flex; flex-direction: column; }
  dialog::backdrop { background: rgb(0 0 0 / 0.55); }
  header { display: flex; justify-content: space-between; align-items: center; padding: 14px 16px 10px; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; }
  .shortcuts { display: flex; gap: 6px; padding: 0 16px 10px; flex-wrap: wrap; }
  .chip { height: 28px; padding: 0 12px; border-radius: 99px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: inherit; font-size: 12.5px; cursor: pointer; }
  .chip.on, .chip:hover { border-color: var(--accent); color: var(--accent); }
  .crumbs { display: flex; align-items: center; gap: 6px; padding: 6px 12px; border-top: 1px solid var(--border); border-bottom: 1px solid var(--border); background: var(--surface-2); }
  .trail { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; font-size: 12px; color: var(--text-3); min-width: 0; }
  .trail button { border: none; background: none; padding: 2px 4px; border-radius: 4px; font: inherit; color: var(--text-2); cursor: pointer; }
  .trail button:hover { background: var(--surface); color: var(--text); }
  .trail button:last-of-type { color: var(--text); font-weight: 600; }
  .dirs { list-style: none; margin: 0; padding: 6px; overflow-y: auto; flex: 1; min-height: 180px; }
  .dirs.loading { opacity: 0.6; }
  .dirs button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 10px; border: none; border-radius: var(--r-sm); background: none; font: inherit; font-size: 13.5px; color: var(--text); text-align: left; cursor: pointer; }
  .dirs button:hover { background: var(--surface-2); }
  .dirs button :global(svg) { color: var(--accent); flex: none; }
  .dirs span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .none { padding: 16px 10px; font-size: 13px; color: var(--text-3); }
  .err { margin: 0; padding: 8px 16px; font-size: 12.5px; color: var(--danger); }
  footer { display: flex; align-items: center; gap: 8px; padding: 12px 16px; border-top: 1px solid var(--border); }
  .spacer { flex: 1; }
  .new { display: flex; gap: 8px; width: 100%; }
  .new input { flex: 1; height: 32px; padding: 0 10px; font-size: 13px; }
</style>
