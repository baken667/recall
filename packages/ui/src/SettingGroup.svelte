<!-- Rows that belong together, on one card. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    label?: string
    /** Under the card. */
    note?: string
    /** `Setting`s, or anything else that draws its own lines. */
    children: Snippet
  }
  let { label, note, children }: Props = $props()
</script>

<section class="mb-5">
  {#if label}<h3 class="mb-1.5 text-sm text-faded">{label}</h3>{/if}
  <div class="rounded-xl bg-ink/4 px-3.5">{@render children()}</div>
  {#if note}<p class="mt-2 text-pretty text-sm text-faded">{note}</p>{/if}
</section>
