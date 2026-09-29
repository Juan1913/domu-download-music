<script lang="ts">
  import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
  import LinkSimple from 'phosphor-svelte/lib/LinkSimpleIcon'
  import MagnifyingGlass from 'phosphor-svelte/lib/MagnifyingGlassIcon'
  import Question from 'phosphor-svelte/lib/QuestionIcon'
  import VinylRecord from 'phosphor-svelte/lib/VinylRecordIcon'
  import { downloads } from './downloads.svelte'
  import type { View } from './types'

  let { view = $bindable() }: { view: View } = $props()

  const menu = [
    { id: 'search', label: 'Buscar', icon: MagnifyingGlass },
    { id: 'downloads', label: 'Descargas', icon: DownloadSimple },
    { id: 'check', label: 'Comprobar enlace', icon: LinkSimple },
  ] as const
</script>

<nav class="sidebar" aria-label="Principal">
  <a class="brand" href="/" aria-label="DownloadMusic, inicio">
    <span class="logo"><VinylRecord size={18} weight="bold" /></span>
    DownloadMusic
  </a>

  <p class="group">Menú</p>
  <ul>
    {#each menu as item (item.id)}
      {@const Icon = item.icon}
      <li>
        <button class:on={view === item.id} aria-current={view === item.id ? 'page' : undefined} onclick={() => (view = item.id)}>
          <Icon size={18} weight={view === item.id ? 'fill' : 'regular'} />
          <span>{item.label}</span>
          {#if item.id === 'downloads' && downloads.active}<em class="mono">{downloads.active}</em>{/if}
        </button>
      </li>
    {/each}
  </ul>

  <p class="group">Ayuda</p>
  <ul>
    <li>
      <button class:on={view === 'help'} onclick={() => (view = 'help')}>
        <Question size={18} weight={view === 'help' ? 'fill' : 'regular'} />
        <span>Cómo funciona</span>
      </button>
    </li>
  </ul>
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
  .brand { display: flex; align-items: center; gap: 10px; padding: 0 8px 22px; font-weight: 650; font-size: 15px; letter-spacing: -0.01em; text-decoration: none; }
  .logo { display: grid; place-items: center; width: 30px; height: 30px; border-radius: var(--r-sm); background: var(--accent); color: var(--on-accent); }
  .group { margin: 14px 8px 6px; font-size: 12px; color: var(--text-3); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  button {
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
  button:hover { background: var(--surface-2); color: var(--text); }
  button.on { background: var(--accent); color: var(--on-accent); }
  button:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  em { margin-left: auto; font-style: normal; font-size: 11px; padding: 1px 7px; border-radius: 99px; background: var(--accent-soft); color: var(--accent); }
  button.on em { background: rgb(255 255 255 / 0.22); color: var(--on-accent); }
</style>
