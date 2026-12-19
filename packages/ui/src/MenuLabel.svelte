<!-- Names the items below it. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let { children }: { children: Snippet } = $props()
</script>

<div class="px-2 pb-1 pt-1.5 text-xs text-faded">{@render children()}</div>
