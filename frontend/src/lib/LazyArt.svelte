<script module lang="ts">
  /** Resolved art per "artist|album", shared so a picked album keeps its cover. */
  export const artCache = new Map<string, string | null>()
  export const artKey = (artist: string, album: string) => `${artist.toLowerCase()}|${album.toLowerCase()}`
</script>

<script lang="ts">
  import VinylRecord from 'phosphor-svelte/lib/VinylRecordIcon'

  /** Album art: `url` if given, else looked up (Deezer) once it scrolls into view. Fills its parent. */
  let { artist, album, url = null }: { artist: string; album: string; url?: string | null } = $props()

  let el = $state<HTMLElement>()
  let src = $state<string | null>(null)
  let failed = $state(false)

  $effect(() => {
    if (url) {
      src = url
      return
    }
    const key = artKey(artist, album)
    if (artCache.has(key)) {
      src = artCache.get(key) ?? null
      return
    }
    if (!el) return
    const io = new IntersectionObserver(
      async (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return
        io.disconnect()
        try {
          const q = new URLSearchParams({ artist, album })
          const r = await fetch(`/api/art?${q}`)
          const found = ((await r.json()) as { url: string | null }).url
          artCache.set(key, found)
          src = found
        } catch {
          // No art: the placeholder stays.
        }
      },
      { rootMargin: '300px' },
    )
    io.observe(el)
    return () => io.disconnect()
  })
</script>

<span class="art" bind:this={el}>
  {#if src && !failed}
    <img {src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => (failed = true)} />
  {:else}
    <VinylRecord size="40%" weight="light" />
  {/if}
</span>

<style>
  .art { display: grid; place-items: center; width: 100%; height: 100%; color: var(--text-3); background: var(--surface-2); }
  img { width: 100%; height: 100%; object-fit: cover; animation: fade 0.4s ease; }
  @keyframes fade { from { opacity: 0; } }
</style>
