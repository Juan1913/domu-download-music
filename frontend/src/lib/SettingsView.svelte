<script lang="ts">
  import FolderOpen from 'phosphor-svelte/lib/FolderOpenIcon'
  import { downloads } from './downloads.svelte'
  import { picker } from './picker.svelte'
  import { prefs, type Theme } from './prefs.svelte'

  async function changeDir() {
    const dir = await picker.choose(downloads.dir, 'Carpeta de descargas por defecto')
    if (dir) downloads.setDir(dir)
  }

  const themes: { id: Theme; label: string }[] = [
    { id: 'system', label: 'Sistema' },
    { id: 'light', label: 'Claro' },
    { id: 'dark', label: 'Oscuro' },
  ]
</script>

<section class="settings">
  <h1>Ajustes</h1>

  <div class="surface group">
    <div class="row">
      <div class="text">
        <h2>Carpeta de descargas</h2>
        <p>Siempre fuera de la carpeta del programa. Cada descarga puede ir a otra con «Descargar en…».</p>
        <code class="mono" title={downloads.dir}>{downloads.dir || '…'}</code>
      </div>
      <button class="btn" onclick={changeDir}><FolderOpen size={16} /> Cambiar</button>
    </div>

    <div class="row">
      <div class="text">
        <h2 id="deep-label">Búsqueda profunda por defecto</h2>
        <p>Discografía de MusicBrainz, una búsqueda por disco y torrents verificados. Tarda en torno a un minuto.</p>
      </div>
      <label class="switch">
        <input type="checkbox" aria-labelledby="deep-label" checked={prefs.deep} onchange={(e) => prefs.setDeep(e.currentTarget.checked)} />
        <span class="knob" aria-hidden="true"></span>
      </label>
    </div>

    <div class="row">
      <div class="text">
        <h2 id="theme-label">Tema</h2>
        <p>«Sistema» sigue el modo claro u oscuro de tu equipo.</p>
      </div>
      <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
        {#each themes as t (t.id)}
          <button role="radio" aria-checked={prefs.theme === t.id} class:on={prefs.theme === t.id} onclick={() => prefs.setTheme(t.id)}>{t.label}</button>
        {/each}
      </div>
    </div>
  </div>

  <div class="surface group">
    <div class="row">
      <div class="text">
        <h2>Atajos de teclado</h2>
        <p>Para buscar sin tocar el ratón.</p>
      </div>
      <dl class="keys">
        <dt><kbd>/</kbd> o <kbd>Ctrl</kbd> <kbd>K</kbd></dt><dd>Ir al buscador</dd>
        <dt><kbd>Esc</kbd></dt><dd>Detener la búsqueda o salir del buscador</dd>
      </dl>
    </div>
  </div>
</section>

<style>
  .settings { max-width: 760px; padding-top: 24px; }
  h1 { margin: 0 0 16px; font-size: 26px; font-weight: 650; letter-spacing: -0.02em; }
  .group { margin-bottom: 16px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 18px 20px; }
  .row + .row { border-top: 1px solid var(--border); }
  .text { min-width: 0; }
  h2 { margin: 0; font-size: 14px; font-weight: 600; }
  p { margin: 4px 0 0; font-size: 13px; color: var(--text-2); max-width: 56ch; line-height: 1.5; }
  code { display: block; margin-top: 8px; font-size: 12.5px; color: var(--text); overflow-wrap: anywhere; }
  .row > .btn { flex: none; }
  .switch { position: relative; flex: none; cursor: pointer; }
  .switch input { position: absolute; opacity: 0; width: 1px; height: 1px; }
  .knob { display: block; position: relative; width: 38px; height: 22px; border-radius: 99px; background: var(--border-strong); transition: background 0.2s var(--ease); }
  .knob::after { content: ''; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: transform 0.2s var(--ease); }
  .switch input:checked + .knob { background: var(--accent); }
  .switch input:checked + .knob::after { transform: translateX(16px); }
  .switch input:focus-visible + .knob { box-shadow: 0 0 0 3px var(--accent-ring); }
  .segmented { flex: none; display: inline-flex; padding: 2px; gap: 2px; border-radius: var(--r-sm); background: var(--surface-2); border: 1px solid var(--border); }
  .segmented button { border: none; background: none; font: inherit; font-size: 13px; font-weight: 500; color: var(--text-2); padding: 5px 12px; border-radius: 6px; cursor: pointer; }
  .segmented button.on { background: var(--accent); color: var(--on-accent); }
  .keys { flex: none; display: grid; grid-template-columns: auto auto; gap: 8px 14px; margin: 0; font-size: 13px; }
  dt { text-align: right; white-space: nowrap; }
  dd { margin: 0; color: var(--text-2); }
  kbd { display: inline-block; min-width: 22px; padding: 1px 6px; border: 1px solid var(--border-strong); border-bottom-width: 2px; border-radius: 5px; background: var(--surface-2); font-family: var(--mono); font-size: 11.5px; text-align: center; }
  @media (max-width: 640px) {
    .row { flex-direction: column; align-items: flex-start; }
  }
</style>
