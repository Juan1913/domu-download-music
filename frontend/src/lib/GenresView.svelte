<script lang="ts">
  import { onMount } from 'svelte'
  import ArrowLeft from 'phosphor-svelte/lib/ArrowLeftIcon'
  import Plus from 'phosphor-svelte/lib/PlusIcon'
  import ShieldCheck from 'phosphor-svelte/lib/ShieldCheckIcon'
  import Trash from 'phosphor-svelte/lib/TrashIcon'
  import { blockArtist, deleteGenre, exploreGenre, listGenres } from './api'
  import ConfirmButton from './ConfirmButton.svelte'
  import GenreForm from './GenreForm.svelte'
  import LazyArt, { artCache, artKey } from './LazyArt.svelte'
  import { toasts } from './toasts.svelte'
  import type { GenreAlbum, GenreDef, GenreResult } from './types'

  /** `onpick(artist, album?)`: search an artist's links, optionally opening one album. */
  let { onpick }: { onpick: (artist: string, album?: string, cover?: string | null) => void } = $props()

  let genres = $state<GenreDef[]>([])
  let selected = $state<GenreDef | null>(null)
  let editing = $state<GenreDef | null | 'new'>(null)
  let result = $state<GenreResult | null>(null)
  let status = $state('')
  let error = $state<string | null>(null)
  let showHidden = $state(false)
  let stop: (() => void) | null = null

  async function load() {
    try {
      genres = (await listGenres()).genres
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  }
  onMount(load)

  function open(g: GenreDef) {
    stop?.()
    selected = g
    result = null
    error = null
    showHidden = false
    status = 'Preparando…'
    window.scrollTo({ top: 0 })
    stop = exploreGenre(g.id, (ev) => {
      if (ev.type === 'status') status = ev.message
      else if (ev.type === 'error') {
        error = ev.message
        status = ''
      } else {
        result = ev.result
        status = ''
      }
    })
  }

  function back() {
    stop?.()
    selected = null
    result = null
  }

  async function remove(g: GenreDef) {
    try {
      await deleteGenre(g.id)
      toasts.push('info', `Género «${g.name}» borrado`)
      if (selected?.id === g.id) back()
      await load()
    } catch (e) {
      toasts.push('error', e instanceof Error ? e.message : String(e))
    }
  }

  async function setBlocked(artist: string, blocked: boolean) {
    try {
      await blockArtist(artist, blocked)
      toasts.push('info', blocked ? `«${artist}» oculto en los géneros filtrados` : `«${artist}» se mostrará de nuevo`)
      if (selected) open(selected)
    } catch (e) {
      toasts.push('error', e instanceof Error ? e.message : String(e))
    }
  }

  function rules(g: GenreDef): string[] {
    const r: string[] = []
    if (g.genre) r.push(g.genre)
    if (g.style) r.push(`estilo ${g.style}`)
    for (const s of g.require_styles) r.push(`+ ${s}`)
    if (g.country) r.push(g.country)
    if (g.years) r.push(`${g.years[0]}-${g.years[1]}`)
    for (const s of [...g.exclude_genres, ...g.exclude_styles]) r.push(`sin ${s}`)
    if (g.screen_rac) r.push('sin RAC')
    return r
  }

  function pick(a: GenreAlbum) {
    // "Various" compilations: search the album title instead of an artist.
    if (/^various$/i.test(a.artist)) onpick(a.title)
    else onpick(a.artist, a.title, a.cover ?? artCache.get(artKey(a.artist, a.title)) ?? null)
  }
</script>

{#if editing}
  <section class="page">
    <GenreForm
      initial={editing === 'new' ? null : editing}
      oncancel={() => (editing = null)}
      onsaved={async (g) => {
        editing = null
        await load()
        open(g)
      }} />
  </section>
{:else if selected}
  <section class="page">
    <button class="back" onclick={back}><ArrowLeft size={16} /> Géneros</button>
    <header class="ghead">
      <div>
        <p class="kicker">{selected.builtin ? 'Género' : 'Tu género'}</p>
        <h1>{selected.name}</h1>
        {#if selected.description}<p class="desc">{selected.description}</p>{/if}
        <ul class="rules" aria-label="Reglas">
          {#each rules(selected) as r (r)}<li>{r}</li>{/each}
        </ul>
      </div>
      {#if !selected.builtin}
        <div class="gactions">
          <button class="btn" onclick={() => (editing = selected)}>Editar</button>
          <ConfirmButton class="quiet" label="Borrar género" confirmLabel="¿Borrar?" onconfirm={() => selected && remove(selected)}>
            <Trash size={16} />
          </ConfirmButton>
        </div>
      {/if}
    </header>

    {#if error}
      <p class="err" role="alert">{error}</p>
    {:else if !result}
      <p class="status live">{status}</p>
      <div class="grid">
        {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}<div class="card sk"><span class="art"></span><span class="l1"></span><span class="l2"></span></div>{/each}
      </div>
    {:else}
      <p class="summary">
        <b class="mono">{result.albums.length}</b> discos de <b class="mono">{result.artists.length}</b> artistas, ordenados por cuántos
        coleccionistas los tienen en Discogs.
        {#if result.discogs_total > result.albums.length}
          <span class="muted">Discogs tiene {result.discogs_total.toLocaleString('es')} en total; aquí van los más populares.</span>
        {/if}
      </p>

      {#if result.hidden.length}
        <div class="hidden">
          <ShieldCheck size={18} weight="fill" />
          <p>
            <b>{result.hidden.length} {result.hidden.length === 1 ? 'artista oculto' : 'artistas ocultos'}</b> por RAC o nazismo.
            <button class="link" onclick={() => (showHidden = !showHidden)}>{showHidden ? 'Ocultar lista' : 'Ver cuáles'}</button>
          </p>
        </div>
        {#if showHidden}
          <ul class="hidden-list">
            {#each result.hidden as h (h.artist)}
              <li>
                <span>{h.artist}</span>
                <em>{h.reason}</em>
                {#if h.reason.includes('MusicBrainz')}
                  <button class="link" onclick={() => setBlocked(h.artist, false)} title="Por si es otra banda con el mismo nombre">Mostrar igualmente</button>
                {:else}
                  <button class="link" onclick={() => setBlocked(h.artist, false)}>Desbloquear</button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {/if}

      <h2>Artistas clave</h2>
      <div class="artists">
        {#each result.artists.slice(0, 18) as a (a.name)}
          <span class="artist">
            <button class="chip" onclick={() => onpick(a.name)} title="Buscar enlaces de {a.name}">
              {a.name} <span class="mono">{a.albums}</span>
            </button>
            {#if selected.screen_rac}
              <button class="hide" title="Ocultar este artista en los géneros filtrados" aria-label="Ocultar {a.name}" onclick={() => setBlocked(a.name, true)}>×</button>
            {/if}
          </span>
        {/each}
      </div>

      <h2>Discos</h2>
      <div class="grid">
        {#each result.albums as a (a.master_id)}
          <button class="card" onclick={() => pick(a)} title="Buscar enlaces de «{a.title}»">
            <span class="art"><LazyArt artist={a.artist} album={a.title} url={a.cover} /></span>
            <span class="title">{a.title}</span>
            <span class="by">{a.artist}</span>
            <span class="meta mono">{a.year ?? '----'}{a.country ? ` ${a.country}` : ''}</span>
          </button>
        {/each}
      </div>
    {/if}
  </section>
{:else}
  <section class="page">
    <header class="top">
      <div>
        <h1>Géneros</h1>
        <p class="lead">
          Explora una escena con la clasificación de Discogs: ska jamaicano sin ska punk, early reggae sin roots, Oi! sin bandas RAC.
          Pulsa un disco y Domu busca sus enlaces.
        </p>
      </div>
      <button class="btn primary" onclick={() => (editing = 'new')}><Plus size={16} weight="bold" /> Crear género</button>
    </header>

    {#if error}<p class="err" role="alert">{error}</p>{/if}

    <div class="genres">
      {#each genres as g (g.id)}
        <button class="gcard" class:mine={!g.builtin} onclick={() => open(g)}>
          <span class="gname">{g.name}{#if !g.builtin}<em>tuyo</em>{/if}</span>
          {#if g.description}<span class="gdesc">{g.description}</span>{/if}
          <span class="grules">{rules(g).join(' · ')}</span>
        </button>
      {/each}
    </div>
  </section>
{/if}

<style>
  .page { padding-top: 24px; }
  .top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: 16px; margin-bottom: 24px; }
  h1 { margin: 0; font-size: clamp(30px, 4vw, 46px); font-weight: 750; letter-spacing: -0.04em; line-height: 1.05; }
  .lead { margin: 10px 0 0; max-width: 62ch; font-size: 14.5px; line-height: 1.55; color: var(--text-2); }
  h2 { margin: 28px 0 14px; font-size: 20px; font-weight: 700; letter-spacing: -0.02em; }

  .genres { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
  .gcard {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 150px;
    padding: 18px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: radial-gradient(120% 100% at 100% 0%, var(--accent-soft), transparent 55%), var(--surface);
    font: inherit;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.2s, transform 0.25s var(--ease);
  }
  .gcard:hover { border-color: var(--accent); transform: translateY(-2px); }
  .gcard:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  .gname { font-size: 17px; font-weight: 700; letter-spacing: -0.02em; }
  .gname em { margin-left: 8px; padding: 1px 7px; border-radius: 99px; background: var(--accent); color: var(--on-accent); font-style: normal; font-size: 11px; font-weight: 600; vertical-align: middle; }
  .gdesc { font-size: 13px; line-height: 1.45; color: var(--text-2); }
  .grules { margin-top: auto; font-family: var(--mono); font-size: 11.5px; color: var(--text-3); }

  .back { display: inline-flex; align-items: center; gap: 6px; margin-bottom: 14px; padding: 6px 10px 6px 6px; border: none; border-radius: var(--r-sm); background: none; font: inherit; font-size: 13px; font-weight: 550; color: var(--text-2); cursor: pointer; }
  .back:hover { background: var(--surface-2); color: var(--text); }
  .ghead { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; padding: 26px 28px; border-radius: var(--r-md); border: 1px solid var(--border); background: radial-gradient(120% 140% at 100% 0%, var(--accent-soft), transparent 60%), var(--surface); }
  .kicker { margin: 0 0 4px; font-size: 12.5px; font-weight: 600; color: var(--text-2); }
  .desc { margin: 10px 0 0; max-width: 64ch; font-size: 14px; line-height: 1.5; color: var(--text-2); }
  .rules { display: flex; flex-wrap: wrap; gap: 6px; margin: 14px 0 0; padding: 0; list-style: none; }
  .rules li { padding: 3px 9px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--border); font-family: var(--mono); font-size: 11.5px; color: var(--text-2); }
  .gactions { display: flex; gap: 6px; }

  .status { margin: 18px 0; font-size: 13px; color: var(--text-2); display: flex; align-items: center; gap: 8px; }
  .status.live::before { content: ''; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); animation: pulse 1.4s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.25; } }
  .summary { margin: 18px 0 0; font-size: 13.5px; color: var(--text-2); }
  .summary b { color: var(--text); }
  .muted { color: var(--text-3); }
  .err { margin: 18px 0; font-size: 13.5px; color: var(--danger); }

  .hidden { display: flex; align-items: center; gap: 10px; margin-top: 14px; padding: 10px 14px; border-radius: var(--r-sm); background: var(--accent-soft); font-size: 13px; }
  .hidden :global(svg) { color: var(--accent); flex: none; }
  .hidden p { margin: 0; }
  .hidden-list { display: flex; flex-direction: column; gap: 2px; margin: 8px 0 0; padding: 6px; list-style: none; border-radius: var(--r-sm); border: 1px solid var(--border); background: var(--surface); max-height: 260px; overflow: auto; }
  .hidden-list li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: 12px; align-items: center; padding: 4px 8px; font-size: 13px; }
  .hidden-list em { font-style: normal; font-size: 12px; color: var(--text-3); }
  .link { padding: 0; border: none; background: none; font: inherit; font-size: 12.5px; font-weight: 600; color: var(--accent); cursor: pointer; }
  .link:hover { text-decoration: underline; text-underline-offset: 3px; }

  .artists { display: flex; flex-wrap: wrap; gap: 6px; }
  .artist { display: inline-flex; align-items: center; }
  .chip { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 12px; border-radius: 99px; border: 1px solid var(--border); background: var(--surface); color: var(--text); font: inherit; font-size: 13px; font-weight: 550; cursor: pointer; }
  .chip span { font-size: 11.5px; color: var(--text-3); }
  .chip:hover { border-color: var(--accent); color: var(--accent); }
  .hide { width: 22px; height: 22px; margin-left: -6px; border: none; border-radius: 50%; background: none; color: var(--text-3); font-size: 16px; line-height: 1; cursor: pointer; opacity: 0; transition: opacity 0.15s; }
  .artist:hover .hide, .hide:focus-visible { opacity: 1; }
  .hide:hover { color: var(--danger); }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 22px 18px; }
  .card { display: flex; flex-direction: column; gap: 3px; padding: 10px; margin: -10px; border: none; border-radius: var(--r-md); background: none; font: inherit; color: var(--text); text-align: left; cursor: pointer; }
  .card:hover { background: var(--surface); }
  .card:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  .art { display: grid; place-items: center; aspect-ratio: 1; margin-bottom: 8px; border-radius: 10px; overflow: hidden; background: var(--surface-2); color: var(--text-3); box-shadow: 0 8px 24px rgb(0 0 0 / 0.25); transition: transform 0.3s var(--ease); }
  .card:hover .art { transform: translateY(-4px); }
  .title { font-size: 13.5px; font-weight: 600; line-height: 1.3; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .by { font-size: 12.5px; color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta { font-size: 11.5px; color: var(--text-3); }
  .sk { cursor: default; }
  .sk .art { animation: shimmer 1.4s ease-in-out infinite; box-shadow: none; }
  .sk .l1, .sk .l2 { height: 10px; border-radius: 4px; background: var(--surface-2); animation: shimmer 1.4s ease-in-out infinite; }
  .sk .l1 { width: 80%; margin-top: 4px; }
  .sk .l2 { width: 50%; margin-top: 6px; }
  @keyframes shimmer { 50% { opacity: 0.45; } }
  @media (max-width: 640px) {
    .ghead { flex-direction: column; padding: 20px; }
    .grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 18px 14px; }
  }
</style>
