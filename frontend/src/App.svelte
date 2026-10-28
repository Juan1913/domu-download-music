<script lang="ts">
  import { onMount, tick } from 'svelte'
  import ClockCounterClockwise from 'phosphor-svelte/lib/ClockCounterClockwiseIcon'
  import MagnifyingGlass from 'phosphor-svelte/lib/MagnifyingGlassIcon'
  import Warning from 'phosphor-svelte/lib/WarningIcon'
  import AlbumGrid from './lib/AlbumGrid.svelte'
  import AlbumHeader from './lib/AlbumHeader.svelte'
  import { albumStats, groupOf } from './lib/albumStats'
  import { search } from './lib/api'
  import ArtistHero from './lib/ArtistHero.svelte'
  import CheckLink from './lib/CheckLink.svelte'
  import Cover from './lib/Cover.svelte'
  import { downloads } from './lib/downloads.svelte'
  import DownloadsPanel from './lib/DownloadsPanel.svelte'
  import DownloadsView from './lib/DownloadsView.svelte'
  import FilterBar from './lib/FilterBar.svelte'
  import { filters } from './lib/filters.svelte'
  import { hostLabel } from './lib/format'
  import FolderPicker from './lib/FolderPicker.svelte'
  import HelpView from './lib/HelpView.svelte'
  import Logo from './lib/Logo.svelte'
  import MobileNav from './lib/MobileNav.svelte'
  import NowBar from './lib/NowBar.svelte'
  import { applyTheme, prefs } from './lib/prefs.svelte'
  import { type Group, groupMirrors, type Sort, sortResults } from './lib/rank'
  import { recents } from './lib/recents.svelte'
  import ResultRow from './lib/ResultRow.svelte'
  import SettingsView from './lib/SettingsView.svelte'
  import Sidebar from './lib/Sidebar.svelte'
  import GenresView from './lib/GenresView.svelte'
  import { toasts } from './lib/toasts.svelte'
  import Toaster from './lib/Toaster.svelte'
  import type { Album, Discography, Progress, SearchResult, View } from './lib/types'

  /** "albums": discography grid; "all": every link in one filterable list. */
  type Mode = 'albums' | 'all'

  let view = $state<View>('search')
  let query = $state('')
  let searchedFor = $state('')
  let running = $state(false)
  let status = $state('')
  let warnings = $state<string[]>([])
  let progress = $state<Progress | null>(null)
  let results = $state<SearchResult[]>([])
  let discography = $state<Discography | null>(null)
  let selectedAlbum = $state<Album | null>(null)
  let mode = $state<Mode>('albums')
  let sort = $state<Sort>('quality')
  let connectionLost = $state(false)
  let stop: (() => void) | null = null
  let searchInput = $state<HTMLInputElement>()
  let mainEl = $state<HTMLElement>()

  const examples = ['Ramones', 'Cock Sparrer', 'Perkele', 'The Clash']
  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)

  $effect(() => {
    const where = view === 'search' && searchedFor ? (selectedAlbum?.title ?? searchedFor) : null
    document.title = where ? `${where} - Domu` : 'Domu'
  })

  /** Results that pass the filters (format, quality, source, verified). */
  const matching = $derived(results.filter(filters.matches))
  /** Per-album link counts: `allStats` for the artist summary, `stats` for the filtered grid. */
  const allStats = $derived(albumStats(results))
  const stats = $derived(albumStats(matching))
  const hasDiscography = $derived(!!discography && discography.albums.length > 0)
  const albumsFound = $derived((discography?.albums ?? []).filter((a) => allStats.has(a.title)).length)
  const coverOf = $derived(new Map((discography?.albums ?? []).map((a) => [a.title, a.id])))

  /** Hero art: first studio album with links, else the first album at all. */
  const heroCover = $derived.by(() => {
    const albums = discography?.albums ?? []
    return (albums.find((a) => groupOf(a) === 'studio' && allStats.has(a.title)) ?? albums[0])?.id ?? null
  })
  $effect(() => {
    if (searchedFor && heroCover) recents.setCover(searchedFor, heroCover)
  })

  /** Links in view: the open album's, or the whole artist's. Filters narrow it further. */
  const scoped = $derived(selectedAlbum ? results.filter((r) => r.album_match === selectedAlbum!.title) : results)
  const counts = $derived({
    all: results.length,
    lossless: results.filter((r) => r.quality.tier === 'lossless').length,
    lossy: results.filter((r) => r.quality.tier === 'lossy').length,
    torrents: results.filter((r) => r.host === 'torrent').length,
  })

  const filtered = $derived(scoped.filter(filters.matches))
  const groups = $derived(groupMirrors(sortResults(filtered, sort)))
  /** Links that belong to no album: full discographies, tributes, compilations. */
  const others = $derived(groupMirrors(sortResults(matching.filter((r) => !r.album_match), 'quality')))
  /** Best copy of the open album, within the filters when any match. */
  const best = $derived(
    selectedAlbum ? (sortResults(filtered, 'quality')[0] ?? sortResults(scoped, 'quality')[0] ?? null) : null,
  )

  const checkedPct = $derived(progress && progress.links_found ? (progress.links_checked / progress.links_found) * 100 : 0)

  /** Album to open once the discography arrives (picked from a genre page). */
  let pendingAlbum = $state<{ title: string; cover: string | null } | null>(null)

  const simplify = (s: string) =>
    s
      .toLowerCase()
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .replace(/[^a-z0-9]+/g, ' ')
      .trim()

  $effect(() => {
    if (!pendingAlbum || !discography) return
    const want = simplify(pendingAlbum.title)
    const albums = discography.albums
    const hit =
      albums.find((a) => simplify(a.title) === want) ??
      albums.find((a) => simplify(a.title).includes(want) || want.includes(simplify(a.title)))
    if (hit) {
      if (!hit.id && pendingAlbum.cover) hit.cover_url = pendingAlbum.cover
      openAlbum(hit)
    } else {
      toasts.push('info', `No encontré «${pendingAlbum.title}»; te muestro el artista.`)
    }
    pendingAlbum = null
  })

  /** From a genre page: deep-search the artist and open the album if given. */
  function pickFromGenre(artist: string, album?: string, cover?: string | null) {
    pendingAlbum = album ? { title: album, cover: cover ?? null } : null
    query = artist
    run(undefined, true)
  }

  function run(e?: SubmitEvent, forceDeep = false) {
    e?.preventDefault()
    const q = query.trim()
    if (!q) return
    stop?.()
    view = 'search'
    results = []
    warnings = []
    progress = null
    discography = null
    selectedAlbum = null
    mode = 'albums'
    searchedFor = q
    recents.add(q)
    history.replaceState(null, '', `?q=${encodeURIComponent(q)}`)
    connectionLost = false
    running = true
    status = 'Iniciando búsqueda…'
    stop = search(
      q,
      forceDeep || prefs.deep,
      (ev) => {
        switch (ev.type) {
          case 'status':
            status = ev.message
            break
          case 'warning':
            warnings = [...warnings, ev.message]
            break
          case 'discography':
            discography = ev.discography
            break
          case 'progress':
            progress = ev
            break
          case 'result':
            results.push(ev.result)
            break
          case 'done':
            progress = ev
            running = false
            status = ''
            break
        }
      },
      () => {
        if (running) {
          status = 'Se perdió la conexión con el servidor.'
          connectionLost = true
        }
        running = false
      },
      pendingAlbum?.title,
    )
  }

  function searchFor(name: string) {
    query = name
    run()
  }

  async function openAlbum(a: Album | null) {
    selectedAlbum = a
    await tick()
    mainEl?.scrollIntoView({ block: 'start' })
    window.scrollTo({ top: 0 })
  }

  onMount(() => {
    applyTheme(prefs.theme)
    downloads.loadSettings()
    const q = new URLSearchParams(location.search).get('q')
    if (q) searchFor(q)
    else searchInput?.focus()
  })

  function cancel() {
    stop?.()
    running = false
    status = 'Búsqueda detenida.'
  }

  /** "/" or Ctrl/Cmd+K jump to search; Esc stops a search or leaves the box. */
  function onKey(e: KeyboardEvent) {
    const typing = e.target instanceof HTMLElement && e.target.closest('input, textarea, select, [contenteditable]')
    if ((e.key === 'k' && (e.ctrlKey || e.metaKey)) || (e.key === '/' && !typing)) {
      e.preventDefault()
      view = 'search'
      searchInput?.focus()
      searchInput?.select()
    } else if (e.key === 'Escape' && e.target === searchInput) {
      if (running) cancel()
      else searchInput?.blur()
    }
  }

</script>

<svelte:window onkeydown={onKey} />

<a class="skip" href="#contenido">Saltar al contenido</a>

{#snippet linkList(list: Group[])}
  <div class="cols" aria-hidden="true">
    <span>#</span><span></span><span>Disco y calidad</span><span>Fuente</span><span class="r">Tamaño</span><span></span>
  </div>
  <div class="list">
    {#each list as g, i (g.lead.id)}
      <ResultRow
        result={g.lead}
        mirrors={g.mirrors}
        index={i + 1}
        coverId={g.lead.album_match ? coverOf.get(g.lead.album_match) : null} />
    {/each}
  </div>
{/snippet}

{#snippet skeleton()}
  <div class="list" aria-label="Cargando resultados">
    {#each [0, 1, 2, 3, 4] as i (i)}
      <div class="skeleton" style:--d="{i * 90}ms">
        <span class="b sq"></span><span class="b w2"></span><span class="b w3"></span><span class="b w4"></span>
      </div>
    {/each}
  </div>
{/snippet}

<div class="app">
  <Sidebar bind:view />

  <main id="contenido" tabindex="-1" bind:this={mainEl}>
    <a class="mobile-brand" href="/" aria-label="Domu, inicio"><Logo size={26} /> domu</a>
    <form class="search" onsubmit={run} role="search">
      <div class="field">
        <MagnifyingGlass size={17} />
        <input
          bind:this={searchInput}
          bind:value={query}
          type="search"
          placeholder="Busca un grupo o artista"
          aria-label="Grupo o artista"
          autocomplete="off" />
        <kbd class="hint" aria-hidden="true">{isMac ? '⌘' : 'Ctrl'} K</kbd>
      </div>
      <label class="switch" title="Discografía de MusicBrainz, una búsqueda por disco y torrents. Tarda en torno a un minuto.">
        <input type="checkbox" checked={prefs.deep} disabled={running} onchange={(e) => prefs.setDeep(e.currentTarget.checked)} />
        <span class="knob" aria-hidden="true"></span>
        Profunda
      </label>
      {#if running}
        <button type="button" class="btn" onclick={cancel}>Detener</button>
      {:else}
        <button class="btn primary" disabled={!query.trim()}>Buscar</button>
      {/if}
    </form>
    {#if running}
      <div class="progress" aria-hidden="true"><span style:width="{Math.max(checkedPct, 4)}%"></span></div>
    {/if}

    {#if view === 'downloads'}
      <DownloadsView
        onsearch={() => {
          view = 'search'
          searchInput?.focus()
        }} />
    {:else if view === 'check'}
      <div class="page narrow"><h1 class="page-title">Comprobar un enlace</h1><CheckLink /></div>
    {:else if view === 'genres'}
      <GenresView onpick={pickFromGenre} />
    {:else if view === 'settings'}
      <SettingsView />
    {:else if view === 'help'}
      <HelpView />
    {:else if searchedFor}
      {#if selectedAlbum}
        <AlbumHeader
          album={selectedAlbum}
          artist={discography?.artist ?? searchedFor}
          stats={allStats.get(selectedAlbum.title)}
          {best}
          onback={() => openAlbum(null)} />
        <section class="tracks">
          <header><h2>Enlaces del disco</h2></header>
          <FilterBar scope={scoped} shown={filtered.length} bind:sort />
          {#if groups.length}
            {@render linkList(groups)}
          {:else}
            <div class="empty">
              <p class="big">Este disco no tiene enlaces con estos filtros.</p>
              <button class="more" onclick={() => filters.reset()}>Quitar filtros</button>
            </div>
          {/if}
        </section>
      {:else}
        <ArtistHero
          name={discography?.artist ?? searchedFor}
          disambiguation={discography?.disambiguation}
          coverId={heroCover}
          {albumsFound}
          albumsTotal={discography?.albums.length ?? 0}
          lossless={counts.lossless}
          lossy={counts.lossy}
          torrents={counts.torrents}
          {progress}
          {status}
          {running}
          {connectionLost}
          onretry={() => searchFor(searchedFor)} />

        {#each warnings as w}
          <p class="notice"><Warning size={16} weight="bold" /><span>{w}</span></p>
        {/each}

        {#if hasDiscography}
          <div class="modes" role="tablist" aria-label="Vista">
            <button role="tab" aria-selected={mode === 'albums'} class:on={mode === 'albums'} onclick={() => (mode = 'albums')}>Discos</button>
            <button role="tab" aria-selected={mode === 'all'} class:on={mode === 'all'} onclick={() => (mode = 'all')}>
              Todos los enlaces <span class="mono">{counts.all}</span>
            </button>
          </div>
        {/if}

        {#if hasDiscography && mode === 'albums'}
          <FilterBar scope={results} shown={matching.length} bind:sort showSort={false} />
          <AlbumGrid albums={discography!.albums} {stats} filtering={filters.active > 0} onopen={openAlbum} />
          {#if others.length}
            <section class="tracks">
              <header>
                <h2>Discografías, recopilatorios y otros <span class="count mono">{others.length}</span></h2>
              </header>
              {@render linkList(others.slice(0, 8))}
              {#if others.length > 8}
                <button class="more" onclick={() => (mode = 'all')}>Ver los {counts.all} enlaces con filtros</button>
              {/if}
            </section>
          {:else if running && !results.length}
            {@render skeleton()}
          {/if}
        {:else}
          <section class="tracks">
            <header><h2>Enlaces disponibles</h2></header>
            <FilterBar scope={scoped} shown={filtered.length} bind:sort />
            {#if groups.length}
              {@render linkList(groups)}
            {:else if running}
              {@render skeleton()}
            {:else}
              <div class="empty">
                {#if results.length}
                  <p class="big">Ningún resultado con estos filtros.</p>
                  <p>Prueba con otro formato o una calidad mínima más baja.</p>
                  <button class="more" onclick={() => filters.reset()}>Quitar filtros</button>
                {:else}
                  <p class="big">No hay enlaces disponibles para «{searchedFor}».</p>
                  <p>Prueba otra grafía del nombre, activa la búsqueda profunda o comprueba un enlace concreto.</p>
                {/if}
              </div>
            {/if}
          </section>
        {/if}
      {/if}
    {:else}
      <section class="intro">
        <h1>Encuentra tu próximo disco.</h1>
        <p>Rastreamos blogs, la web y torrents, y solo te enseñamos lo que sigue disponible, en FLAC o MP3.</p>
        <div class="examples">
          {#each examples as name (name)}
            <button class="chip" onclick={() => searchFor(name)}>{name}</button>
          {/each}
        </div>
      </section>

      {#if recents.items.length}
        <section class="recent-grid">
          <h2>Vuelve a escuchar</h2>
          <div class="rgrid">
            {#each recents.items as r (r.q)}
              <button class="rcard" onclick={() => searchFor(r.q)}>
                <span class="rart"><Cover id={r.cover} /></span>
                <span class="rname">{r.q}</span>
                <span class="rsub">Artista</span>
              </button>
            {/each}
          </div>
        </section>
      {/if}
    {/if}
  </main>

  <aside class="right">
    {#if view !== 'downloads'}
      <DownloadsPanel limit={4} onmore={() => (view = 'downloads')} />
    {/if}
    <section class="surface recents">
      <h2><ClockCounterClockwise size={15} /> Búsquedas recientes</h2>
      {#if recents.items.length}
        <ul>
          {#each recents.items as r (r.q)}
            <li>
              <button onclick={() => searchFor(r.q)}>
                <span class="avatar" aria-hidden="true">
                  {#if r.cover}<Cover id={r.cover} />{:else}{r.q.trim().charAt(0).toUpperCase()}{/if}
                </span>
                <span class="rname">{r.q}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">Tus búsquedas aparecerán aquí.</p>
      {/if}
    </section>
  </aside>
</div>

<NowBar onopen={() => (view = 'downloads')} />
<MobileNav bind:view />
<Toaster />
<FolderPicker />

<style>
  .app {
    display: grid;
    grid-template-columns: 232px minmax(0, 1fr) 300px;
    min-height: 100dvh;
  }
  main { min-width: 0; padding: 20px 32px 120px; }
  .right {
    position: sticky;
    top: 0;
    height: 100dvh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px 20px 110px;
    border-left: 1px solid var(--border);
    background: var(--sidebar);
  }
  .right :global(.surface) { box-shadow: none; }

  .search { display: flex; align-items: center; gap: 14px; }
  .field { position: relative; flex: 1; max-width: 560px; display: flex; align-items: center; }
  .field :global(svg) { position: absolute; left: 16px; color: var(--text-3); pointer-events: none; }
  .field input { width: 100%; height: 42px; padding: 0 64px 0 44px; font-size: 14px; border-radius: 999px; background: var(--surface); }
  .field input::-webkit-search-cancel-button { display: none; }
  .hint { position: absolute; right: 14px; padding: 1px 7px; border: 1px solid var(--border-strong); border-radius: 5px; font-family: var(--mono); font-size: 11px; color: var(--text-3); pointer-events: none; }
  .field input:focus + .hint { display: none; }
  .skip { position: absolute; left: 12px; top: -48px; z-index: 50; padding: 8px 14px; border-radius: var(--r-sm); background: var(--accent); color: var(--on-accent); font-weight: 600; text-decoration: none; }
  .skip:focus { top: 12px; }
  main:focus { outline: none; }
  .mobile-brand { display: none; align-items: center; gap: 8px; margin-bottom: 14px; font-weight: 700; font-size: 18px; letter-spacing: -0.04em; text-decoration: none; }
  .search .btn { height: 38px; padding: 0 18px; }

  .switch { position: relative; display: inline-flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text-2); cursor: pointer; user-select: none; white-space: nowrap; }
  .switch input { position: absolute; opacity: 0; width: 1px; height: 1px; }
  .knob { position: relative; width: 32px; height: 19px; border-radius: 99px; background: var(--border-strong); transition: background 0.2s var(--ease); }
  .knob::after { content: ''; position: absolute; top: 2px; left: 2px; width: 15px; height: 15px; border-radius: 50%; background: #fff; box-shadow: var(--shadow); transition: transform 0.2s var(--ease); }
  .switch input:checked + .knob { background: var(--accent); }
  .switch input:checked + .knob::after { transform: translateX(13px); }
  .switch input:focus-visible + .knob { box-shadow: 0 0 0 3px var(--accent-ring); }
  .switch input:disabled + .knob { opacity: 0.5; }

  .progress { height: 2px; margin-top: 14px; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
  .progress span { display: block; height: 100%; background: var(--accent); transition: width 0.5s var(--ease); }

  .notice { display: flex; gap: 10px; align-items: flex-start; margin: -12px 0 20px; padding: 10px 12px; border-radius: var(--r-sm); background: var(--warn-soft); color: var(--warn); font-size: 13px; }
  .notice :global(svg) { flex: none; margin-top: 1px; }

  .modes { display: inline-flex; gap: 4px; margin-bottom: 22px; padding: 3px; border-radius: 999px; background: var(--surface-2); border: 1px solid var(--border); }
  .modes button { border: none; background: none; font: inherit; font-size: 13px; font-weight: 550; color: var(--text-2); padding: 6px 16px; border-radius: 999px; cursor: pointer; }
  .modes button span { margin-left: 4px; font-size: 11.5px; opacity: 0.75; }
  .modes button.on { background: var(--text); color: var(--bg); }

  .tracks { margin-bottom: 24px; }
  .tracks header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 12px; }
  .tracks h2 { display: flex; align-items: center; gap: 10px; margin: 0; font-size: 20px; font-weight: 700; letter-spacing: -0.02em; }
  .count { font-size: 13px; font-weight: 500; color: var(--text-3); }
  .more { margin-top: 12px; padding: 0; border: none; background: none; font: inherit; font-size: 13px; font-weight: 600; color: var(--accent); cursor: pointer; }
  .more:hover { text-decoration: underline; text-underline-offset: 3px; }
  .chip { height: 30px; padding: 0 12px; border-radius: 99px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: inherit; font-size: 12.5px; font-weight: 500; cursor: pointer; transition: border-color 0.15s, color 0.15s, background 0.15s; }
  .chip:hover { border-color: var(--border-strong); color: var(--text); }

  .cols {
    display: grid;
    grid-template-columns: 28px 48px minmax(0, 1fr) 136px 76px 174px;
    column-gap: 16px;
    padding: 6px 12px 8px;
    border-bottom: 1px solid var(--border);
    margin-bottom: 6px;
    font-size: 11.5px;
    color: var(--text-3);
  }
  .cols span:first-child { text-align: right; }
  .cols .r { text-align: right; }
  .list { display: flex; flex-direction: column; gap: 2px; }

  .skeleton { display: grid; grid-template-columns: 48px minmax(0, 1fr) 150px 76px; align-items: center; gap: 16px; padding: 10px 12px 10px 56px; }
  .b { height: 10px; border-radius: 4px; background: var(--surface-2); animation: shimmer 1.4s ease-in-out infinite; animation-delay: var(--d); }
  .b.sq { width: 48px; height: 48px; border-radius: 10px; }
  .w2 { width: 60%; }
  .w3 { width: 90px; }
  .w4 { width: 50px; justify-self: end; }
  @keyframes shimmer { 50% { opacity: 0.45; } }

  .empty { padding: 40px 4px; color: var(--text-3); font-size: 13.5px; max-width: 60ch; }
  .empty p { margin: 4px 0; }
  .empty .big { color: var(--text); font-size: 15px; font-weight: 550; }

  .intro {
    margin-top: 28px;
    padding: 64px 44px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background:
      radial-gradient(80% 140% at 0% 0%, var(--accent-soft), transparent 60%),
      radial-gradient(60% 100% at 100% 100%, var(--accent-soft), transparent 60%),
      var(--surface);
  }
  .intro h1 { margin: 0; font-size: clamp(32px, 4.4vw, 52px); line-height: 1.05; letter-spacing: -0.045em; font-weight: 750; }
  .intro p { margin: 14px 0 0; font-size: 16px; line-height: 1.6; color: var(--text-2); max-width: 50ch; }
  .examples { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 28px; }

  .recent-grid { margin-top: 36px; }
  .recent-grid h2 { margin: 0 0 16px; font-size: 20px; font-weight: 700; letter-spacing: -0.02em; }
  .rgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 18px; }
  .rcard { display: flex; flex-direction: column; gap: 3px; padding: 10px; margin: -10px; border: none; border-radius: var(--r-md); background: none; font: inherit; color: var(--text); text-align: left; cursor: pointer; }
  .rcard:hover { background: var(--surface); }
  .rart { display: block; aspect-ratio: 1; border-radius: 50%; overflow: hidden; margin-bottom: 10px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.25); }
  .rcard .rname { font-size: 14px; font-weight: 600; text-transform: capitalize; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rsub { font-size: 12.5px; color: var(--text-3); }

  .page { padding-top: 24px; max-width: 900px; }
  .page.narrow { max-width: 520px; }
  .page-title { margin: 0 0 16px; font-size: 26px; font-weight: 650; letter-spacing: -0.02em; }

  .recents { padding: 14px 16px; }
  .recents h2 { display: flex; align-items: center; gap: 8px; margin: 0 0 10px; font-size: 13px; font-weight: 600; }
  .recents h2 :global(svg) { color: var(--text-3); }
  .recents ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  .recents button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 6px 6px; border: none; border-radius: var(--r-sm); background: none; font: inherit; color: var(--text); text-align: left; cursor: pointer; }
  .recents button:hover { background: var(--surface-2); }
  .avatar { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 50%; overflow: hidden; background: var(--accent-soft); color: var(--accent); font-weight: 650; font-size: 13px; }
  .rname { font-size: 13px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-transform: capitalize; }
  .muted { margin: 0; font-size: 12.5px; color: var(--text-3); }

  @media (max-width: 1280px) {
    .app { grid-template-columns: 220px minmax(0, 1fr); }
    .right { display: none; }
  }
  @media (max-width: 900px) {
    .cols { display: none; }
  }
  @media (max-width: 760px) {
    .app { grid-template-columns: minmax(0, 1fr); }
    .app > :global(.sidebar) { display: none; }
    main { padding: 16px 16px 170px; }
    .hint { display: none; }
    .mobile-brand { display: flex; }
    .search { flex-wrap: wrap; }
    .field { flex-basis: 100%; max-width: none; }
    .search .btn { flex: 1; }
    .intro { padding: 36px 22px; }
    .rgrid { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  }
</style>
