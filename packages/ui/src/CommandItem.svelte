<script lang="ts">
  import { Command } from 'bits-ui'
  import type { Snippet } from 'svelte'

  let { value, onselect, children }: { value: string; onselect: () => void; children: Snippet } = $props()
</script>

<Command.Item {value} onSelect={onselect} class="cursor-pointer rounded-lg px-2.5 py-1.5 data-selected:bg-ink/8 pointer-coarse:py-2.5">
  {@render children()}
</Command.Item>
