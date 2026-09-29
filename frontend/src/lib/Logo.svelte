<script lang="ts">
  let { size = 30 }: { size?: number } = $props()
</script>

<!-- Domu mark: a record (ring + spindle) on the accent tile. -->
<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
  <rect width="32" height="32" rx="9" fill="var(--accent)" />
  <circle cx="16" cy="16" r="9" fill="none" stroke="var(--on-accent)" stroke-width="3" />
  <circle cx="16" cy="16" r="2.5" fill="var(--on-accent)" />
</svg>
