<script lang="ts">
  import { Toolbar } from 'bits-ui'
  import type { Snippet } from 'svelte'
  import { fade } from './motion'

  let { label, style, children }: { label: string; style: string; children: Snippet } = $props()
</script>

<Toolbar.Root aria-label={label} class="popup fixed z-30 flex gap-0.5 p-1" {style}>
  {#snippet child({ props })}<div {...props} out:fade|global>{@render children()}</div>{/snippet}
</Toolbar.Root>
