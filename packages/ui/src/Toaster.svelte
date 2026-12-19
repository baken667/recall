<!-- One short message at a time. Always on the page, so that screen readers notice changes. -->
<script lang="ts">
  import { fade } from './motion'

  let { message }: { message: string | null } = $props()
</script>

<div class="pointer-events-none fixed inset-x-4 bottom-5 z-50 flex justify-center" role="status">
  {#if message}<p class="popup px-3.5 py-2 [--popup-in:0.26s] [--popup-shift:0.625rem]" out:fade={{ duration: 200 }}>{message}</p>{/if}
</div>
