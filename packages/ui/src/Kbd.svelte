<!-- A shortcut, such as `mod+k`, on one plate. -->
<script lang="ts">
  import { isMac, keyNames } from './keys'

  let { keys }: { keys: string } = $props()
</script>

<kbd class="inline-flex h-4.5 flex-none items-center rounded bg-ink/8 px-1.5 font-sans text-xs text-faded">{keyNames(keys).join(isMac ? '' : ' ')}</kbd>
