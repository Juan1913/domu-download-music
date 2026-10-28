<script lang="ts">
  import VinylRecord from 'phosphor-svelte/lib/VinylRecordIcon'

  /** Album art from the Cover Art Archive (or a direct `url`), else a neutral placeholder. Fills its parent. */
  let { id = null, url = null, size = 250 }: { id?: string | null; url?: string | null; size?: 250 | 500 } = $props()
  let failed = $state(false)
  const src = $derived(failed ? null : id ? `https://coverartarchive.org/release-group/${id}/front-${size}` : url)
</script>

{#if src}
  <img {src} alt="" loading="lazy" decoding="async" onerror={() => (failed = true)} />
{:else}
  <div class="ph" aria-hidden="true"><VinylRecord size="42%" weight="light" /></div>
{/if}

<style>
  img, .ph { display: block; width: 100%; height: 100%; border-radius: inherit; }
  img { object-fit: cover; background: var(--surface-2); }
  .ph {
    display: grid;
    place-items: center;
    color: var(--text-3);
    background: radial-gradient(circle at 30% 20%, var(--accent-soft), transparent 60%), var(--surface-2);
  }
</style>
