<script lang="ts">
  import { downloads } from './downloads.svelte'
  import { mainNav, secondaryNav } from './nav'
  import type { View } from './types'

  let { view = $bindable() }: { view: View } = $props()
  const items = [...mainNav, secondaryNav[0]]
</script>

<!-- Bottom tab bar: the sidebar is hidden on narrow screens. -->
<nav class="tabs" aria-label="Principal">
  {#each items as it (it.id)}
    {@const Icon = it.icon}
    <button class:on={view === it.id} aria-current={view === it.id ? 'page' : undefined} onclick={() => (view = it.id)}>
      <span class="ic">
        <Icon size={22} weight={view === it.id ? 'fill' : 'regular'} />
        {#if it.id === 'downloads' && downloads.active}<i class="mono">{downloads.active}</i>{/if}
      </span>
      {it.short}
    </button>
  {/each}
</nav>

<style>
  .tabs {
    display: none;
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 25;
    padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
    background: var(--sidebar);
    border-top: 1px solid var(--border);
  }
  button { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 4px 0; border: none; background: none; font: inherit; font-size: 11px; font-weight: 500; color: var(--text-3); cursor: pointer; }
  button.on { color: var(--accent); }
  .ic { position: relative; display: grid; }
  i { position: absolute; top: -4px; right: -10px; min-width: 16px; padding: 0 4px; border-radius: 99px; background: var(--accent); color: var(--on-accent); font-style: normal; font-size: 10px; line-height: 16px; text-align: center; }
  @media (max-width: 760px) { .tabs { display: flex; } }
</style>
