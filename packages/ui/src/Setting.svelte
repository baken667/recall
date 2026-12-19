<!-- One row of a `SettingGroup`: what it is on the left, the control on the right or below. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    title: string
    hint?: string
    /** For controls that need the whole width. */
    wide?: boolean
    children: Snippet
  }
  let { title, hint, wide = false, children }: Props = $props()
</script>

<div class={['border-t border-ink/7 py-2.5 first:border-0', !wide && 'flex min-h-11 flex-wrap items-center justify-between gap-x-6 gap-y-2']}>
  <div class={['min-w-0', !wide && 'flex-1 basis-40']}>
    <div>{title}</div>
    {#if hint}<p class="mt-0.5 text-pretty text-sm text-faded">{hint}</p>{/if}
  </div>
  <div class={['min-w-0', wide && 'mt-2.5']}>{@render children()}</div>
</div>
