<script lang="ts">
  import { untrack } from 'svelte'
  import { saveGenre } from './api'
  import { toasts } from './toasts.svelte'
  import type { GenreDef } from './types'

  let { initial = null, onsaved, oncancel }: { initial?: GenreDef | null; onsaved: (g: GenreDef) => void; oncancel: () => void } =
    $props()

  // Discogs top-level genres and the styles that matter for these scenes.
  const genres = ['Reggae', 'Rock', 'Funk / Soul', 'Electronic', 'Jazz', 'Hip Hop', 'Latin', 'Pop', 'Blues', 'Folk, World, & Country']
  const styles = [
    'Ska', 'Rocksteady', 'Reggae', 'Roots Reggae', 'Dub', 'Lovers Rock', 'Dancehall', 'Calypso', 'Mento',
    'Oi', 'Punk', 'Hardcore', 'Rockabilly', 'Psychobilly', 'Mod', 'Northern Soul', 'Soul', 'Rhythm & Blues',
    'Garage Rock', 'Hard Rock', 'Post-Punk', 'New Wave',
  ]
  const countries = ['Jamaica', 'UK', 'US', 'Germany', 'France', 'Spain', 'Italy', 'Netherlands', 'Sweden', 'Japan', 'Argentina', 'Mexico']

  // The form is recreated each time it opens, so copying the values once is intended.
  const seed = untrack(() => initial)

  const list = (s: string) => s.split(',').map((x) => x.trim()).filter(Boolean)

  let name = $state(seed?.name ?? '')
  let description = $state(seed?.description ?? '')
  let genre = $state(seed?.genre ?? '')
  let style = $state(seed?.style ?? '')
  let country = $state(seed?.country ?? '')
  let from = $state<number | null>(seed?.years?.[0] ?? null)
  let to = $state<number | null>(seed?.years?.[1] ?? null)
  let requireStyles = $state((seed?.require_styles ?? []).join(', '))
  let excludeStyles = $state((seed?.exclude_styles ?? []).join(', '))
  let excludeGenres = $state((seed?.exclude_genres ?? []).join(', '))
  let screenRac = $state(seed?.screen_rac ?? false)
  let saving = $state(false)
  let error = $state<string | null>(null)

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    saving = true
    error = null
    try {
      const def = await saveGenre({
        id: initial && !initial.builtin ? initial.id : '',
        name,
        description,
        genre: genre || null,
        style: style.trim() || null,
        country: country.trim() || null,
        years: from && to ? [from, to] : null,
        require_styles: list(requireStyles),
        exclude_styles: list(excludeStyles),
        exclude_genres: list(excludeGenres),
        screen_rac: screenRac,
        builtin: false,
      })
      toasts.push('success', `Género «${def.name}» guardado`)
      onsaved(def)
    } catch (err) {
      error = err instanceof Error ? err.message : String(err)
    } finally {
      saving = false
    }
  }
</script>

<form class="surface form" onsubmit={submit}>
  <h2>{initial && !initial.builtin ? 'Editar género' : 'Nuevo género'}</h2>
  <p class="help">
    Se define con la clasificación de Discogs, la que usan los coleccionistas. Ejemplo: el ska jamaicano es género
    <b>Reggae</b> y estilo <b>Ska</b>; el ska punk es <b>Rock</b> y <b>Ska</b>.
  </p>

  <div class="grid">
    <label class="wide">
      <span>Nombre</span>
      <input bind:value={name} required placeholder="Por ejemplo: Ska de Studio One" />
    </label>
    <label class="wide">
      <span>Descripción <em>opcional</em></span>
      <input bind:value={description} placeholder="Qué entra y qué no" />
    </label>

    <label>
      <span>Género de Discogs</span>
      <select bind:value={genre}>
        <option value="">Cualquiera</option>
        {#each genres as g (g)}<option value={g}>{g}</option>{/each}
      </select>
    </label>
    <label>
      <span>Estilo de Discogs</span>
      <input bind:value={style} list="discogs-styles" placeholder="Ska, Oi, Roots Reggae…" />
    </label>
    <label>
      <span>País <em>opcional</em></span>
      <input bind:value={country} list="discogs-countries" placeholder="Jamaica, UK…" />
    </label>
    <div class="years">
      <span>Años <em>opcional</em></span>
      <div>
        <input type="number" min="1900" max="2100" bind:value={from} placeholder="Desde" aria-label="Desde el año" />
        <input type="number" min="1900" max="2100" bind:value={to} placeholder="Hasta" aria-label="Hasta el año" />
      </div>
    </div>

    <label>
      <span>Debe tener también los estilos <em>separados por comas</em></span>
      <input bind:value={requireStyles} placeholder="Punk" />
    </label>
    <label>
      <span>Excluir estilos</span>
      <input bind:value={excludeStyles} placeholder="Punk, Hardcore" />
    </label>
    <label>
      <span>Excluir géneros</span>
      <input bind:value={excludeGenres} placeholder="Rock" />
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={screenRac} />
      <span>Ocultar bandas RAC y nazis</span>
    </label>
  </div>

  {#if error}<p class="err" role="alert">{error}</p>{/if}

  <div class="actions">
    <button type="button" class="btn quiet" onclick={oncancel}>Cancelar</button>
    <button class="btn primary" disabled={saving || !name.trim()}>{saving ? 'Guardando…' : 'Guardar y explorar'}</button>
  </div>

  <datalist id="discogs-styles">{#each styles as s (s)}<option value={s}></option>{/each}</datalist>
  <datalist id="discogs-countries">{#each countries as c (c)}<option value={c}></option>{/each}</datalist>
</form>

<style>
  .form { padding: 22px 24px; margin-bottom: 28px; }
  h2 { margin: 0; font-size: 18px; font-weight: 700; }
  .help { margin: 6px 0 18px; font-size: 13px; color: var(--text-2); max-width: 70ch; line-height: 1.5; }
  .grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 18px; }
  .wide { grid-column: 1 / -1; }
  label, .years { display: flex; flex-direction: column; gap: 6px; font-size: 12.5px; font-weight: 550; color: var(--text-2); }
  em { font-style: normal; font-weight: 400; color: var(--text-3); }
  input, select { height: 36px; padding: 0 10px; font-size: 13.5px; }
  .years div { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .check { flex-direction: row; align-items: center; gap: 8px; align-self: end; height: 36px; cursor: pointer; }
  .check input { height: auto; accent-color: var(--accent); }
  .err { margin: 14px 0 0; font-size: 13px; color: var(--danger); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
  @media (max-width: 640px) { .grid { grid-template-columns: 1fr; } }
</style>
