<script lang="ts">
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import LinkSimple from 'phosphor-svelte/lib/LinkSimpleIcon'
  import { checkLink } from './api'
  import { downloads } from './downloads.svelte'
  import { bytes, qualityLabel, qualitySource } from './format'
  import type { CheckResponse } from './types'

  let url = $state('')
  let checking = $state(false)
  let res = $state<CheckResponse | null>(null)
  let error = $state<string | null>(null)

  async function check(e: SubmitEvent) {
    e.preventDefault()
    if (!url.trim()) return
    checking = true
    res = null
    error = null
    try {
      res = await checkLink(url.trim())
    } catch (err) {
      error = err instanceof Error ? err.message : String(err)
    } finally {
      checking = false
    }
  }
</script>

<section class="surface panel">
  <h2>Comprobar un enlace</h2>
  <form onsubmit={check}>
    <label for="check-url">MEGA, MediaFire, Google Drive, Pixeldrain, Internet Archive o magnet</label>
    <div class="field">
      <LinkSimple size={15} />
      <input id="check-url" bind:value={url} placeholder="https://mega.nz/file/…" autocomplete="off" />
    </div>
    <button class="btn" disabled={checking || !url.trim()}>{checking ? 'Comprobando…' : 'Comprobar'}</button>
  </form>

  {#if error}<p class="bad">{error}</p>{/if}
  {#if res}
    {#if res.valid && res.info && res.quality}
      <div class="ok">
        <strong title={res.info.name}>{res.info.name}</strong>
        <span class="mono">{bytes(res.info.size)} · {qualityLabel(res.quality)}</span>
        {#if res.quality.source !== 'none'}<span class="hint">Calidad {qualitySource(res.quality)}</span>{/if}
        <button class="btn primary" onclick={() => downloads.start(res!.url, { name: res!.info!.name })}>
          <DownloadSimple size={15} weight="bold" />
          Descargar
        </button>
      </div>
    {:else}
      <p class="bad">No disponible: {res.error}</p>
    {/if}
  {/if}
</section>

<style>
  .panel { padding: 14px 16px; }
  h2 { margin: 0 0 10px; font-size: 13px; font-weight: 600; }
  form { display: flex; flex-direction: column; gap: 8px; }
  label { font-size: 12px; color: var(--text-2); }
  .field { position: relative; display: flex; align-items: center; }
  .field :global(svg) { position: absolute; left: 10px; color: var(--text-3); pointer-events: none; }
  .field input { width: 100%; height: 34px; padding: 0 10px 0 32px; font-size: 13px; }
  form .btn { align-self: flex-start; }
  .ok { display: flex; flex-direction: column; gap: 3px; margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--border); font-size: 12.5px; }
  .ok strong { font-weight: 550; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ok span { color: var(--text-2); }
  .ok .hint { color: var(--text-3); font-size: 12px; }
  .ok .btn { margin-top: 8px; align-self: flex-start; }
  .bad { margin: 10px 0 0; font-size: 12.5px; color: var(--danger); overflow-wrap: anywhere; }
</style>
