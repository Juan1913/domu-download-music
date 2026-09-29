<script lang="ts">
  import CheckCircle from 'phosphor-svelte/lib/CheckCircleIcon'
  import Info from 'phosphor-svelte/lib/InfoIcon'
  import WarningCircle from 'phosphor-svelte/lib/WarningCircleIcon'
  import X from 'phosphor-svelte/lib/XIcon'
  import { toasts } from './toasts.svelte'

  const icons = { info: Info, success: CheckCircle, error: WarningCircle }
</script>

<div class="toaster" role="region" aria-label="Notificaciones" aria-live="polite">
  {#each toasts.items as t (t.id)}
    {@const Icon = icons[t.kind]}
    <div class="toast {t.kind}" role={t.kind === 'error' ? 'alert' : 'status'}>
      <Icon size={18} weight="fill" />
      <p>{t.message}</p>
      {#if t.action}
        <button
          class="act"
          onclick={() => {
            t.action?.run()
            toasts.dismiss(t.id)
          }}>{t.action.label}</button>
      {/if}
      <button class="close" aria-label="Cerrar" onclick={() => toasts.dismiss(t.id)}><X size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toaster {
    position: fixed;
    right: 20px;
    bottom: 92px;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(380px, calc(100vw - 32px));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 10px;
    padding: 10px 10px 10px 14px;
    border-radius: var(--r-sm);
    background: var(--surface);
    border: 1px solid var(--border-strong);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.28);
    font-size: 13px;
    animation: rise 0.28s var(--ease);
  }
  .toast :global(svg) { flex: none; }
  .info :global(svg:first-child) { color: var(--accent); }
  .success :global(svg:first-child) { color: var(--ok); }
  .error :global(svg:first-child) { color: var(--danger); }
  p { margin: 0; line-height: 1.4; overflow-wrap: anywhere; }
  .act { padding: 4px 8px; border: none; border-radius: 6px; background: var(--accent-soft); color: var(--accent); font: inherit; font-weight: 600; font-size: 12.5px; cursor: pointer; white-space: nowrap; }
  .act:hover { background: var(--accent); color: var(--on-accent); }
  .close { display: grid; place-items: center; width: 24px; height: 24px; padding: 0; border: none; border-radius: 6px; background: none; color: var(--text-3); cursor: pointer; }
  .close:hover { background: var(--surface-2); color: var(--text); }
  @keyframes rise { from { opacity: 0; transform: translateY(8px); } }
  @media (max-width: 760px) { .toaster { right: 16px; bottom: 150px; } }
</style>
