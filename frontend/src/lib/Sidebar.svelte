<script lang="ts">
  import Monitor from 'phosphor-svelte/lib/MonitorIcon'
  import Moon from 'phosphor-svelte/lib/MoonIcon'
  import Sun from 'phosphor-svelte/lib/SunIcon'
  import { downloads } from './downloads.svelte'
  import Logo from './Logo.svelte'
  import { mainNav, secondaryNav } from './nav'
  import { prefs, type Theme } from './prefs.svelte'
  import type { View } from './types'

  let { view = $bindable() }: { view: View } = $props()

  const themes: { id: Theme; label: string; icon: typeof Sun }[] = [
    { id: 'system', label: 'Tema del sistema', icon: Monitor },
    { id: 'light', label: 'Tema claro', icon: Sun },
    { id: 'dark', label: 'Tema oscuro', icon: Moon },
  ]
</script>

<nav class="sidebar" aria-label="Principal">
  <a class="brand" href="/" aria-label="Domu, inicio">
    <Logo />
    <span>domu</span>
  </a>

  {#snippet item(it: (typeof mainNav)[number])}
    {@const Icon = it.icon}
    <li>
      <button class:on={view === it.id} aria-current={view === it.id ? 'page' : undefined} onclick={() => (view = it.id)}>
        <Icon size={18} weight={view === it.id ? 'fill' : 'regular'} />
        <span>{it.label}</span>
        {#if it.id === 'downloads' && downloads.active}<em class="mono" aria-label="{downloads.active} activas">{downloads.active}</em>{/if}
      </button>
    </li>
  {/snippet}

  <p class="group">Menú</p>
  <ul>{#each mainNav as it (it.id)}{@render item(it)}{/each}</ul>

  <p class="group">General</p>
  <ul>{#each secondaryNav as it (it.id)}{@render item(it)}{/each}</ul>

  <div class="theme" role="radiogroup" aria-label="Tema">
    {#each themes as t (t.id)}
      {@const Icon = t.icon}
      <button role="radio" aria-checked={prefs.theme === t.id} class:on={prefs.theme === t.id} title={t.label} aria-label={t.label} onclick={() => prefs.setTheme(t.id)}>
        <Icon size={16} weight={prefs.theme === t.id ? 'fill' : 'regular'} />
      </button>
    {/each}
  </div>
</nav>

<style>
  .sidebar {
    position: sticky;
    top: 0;
    height: 100dvh;
    display: flex;
    flex-direction: column;
    padding: 20px 14px;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    overflow-y: auto;
  }
  .brand { display: flex; align-items: center; gap: 10px; padding: 0 8px 22px; font-weight: 700; font-size: 19px; letter-spacing: -0.04em; text-decoration: none; }
  .group { margin: 14px 8px 6px; font-size: 12px; color: var(--text-3); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  li button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border: none;
    border-radius: var(--r-sm);
    background: none;
    font: inherit;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--text-2);
    cursor: pointer;
    text-align: left;
    transition: background 0.15s, color 0.15s;
  }
  li button:hover { background: var(--surface-2); color: var(--text); }
  li button.on { background: var(--accent); color: var(--on-accent); }
  button:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  em { margin-left: auto; font-style: normal; font-size: 11px; padding: 1px 7px; border-radius: 99px; background: var(--accent-soft); color: var(--accent); }
  li button.on em { background: rgb(255 255 255 / 0.22); color: var(--on-accent); }
  .theme { margin-top: auto; display: flex; gap: 2px; padding: 3px; border-radius: var(--r-sm); background: var(--surface-2); border: 1px solid var(--border); }
  .theme button { flex: 1; display: grid; place-items: center; height: 30px; border: none; border-radius: 6px; background: none; color: var(--text-3); cursor: pointer; }
  .theme button:hover { color: var(--text); }
  .theme button.on { background: var(--surface); color: var(--accent); box-shadow: var(--shadow); }
</style>
