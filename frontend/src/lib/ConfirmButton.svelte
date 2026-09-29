<script lang="ts">
  import type { Snippet } from 'svelte'

  /**
   * Two-step button for destructive actions: the first click arms it, a second
   * click within a few seconds confirms. Avoids modal "are you sure?" dialogs.
   */
  let {
    onconfirm,
    label,
    confirmLabel = '¿Seguro?',
    class: klass = '',
    children,
  }: { onconfirm: () => void; label: string; confirmLabel?: string; class?: string; children: Snippet } = $props()

  let armed = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  function click() {
    if (armed) {
      clearTimeout(timer)
      armed = false
      onconfirm()
      return
    }
    armed = true
    timer = setTimeout(() => (armed = false), 3000)
  }
</script>

<button class="btn {klass}" class:armed title={armed ? 'Pulsa otra vez para confirmar' : label} aria-label={armed ? confirmLabel : label} onclick={click}>
  {#if armed}<span class="confirm">{confirmLabel}</span>{:else}{@render children()}{/if}
</button>

<style>
  .armed { width: auto !important; padding: 0 10px !important; background: var(--danger-soft) !important; color: var(--danger) !important; }
  .confirm { font-size: 12px; font-weight: 600; white-space: nowrap; }
</style>
