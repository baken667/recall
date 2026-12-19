<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements'

  /** The label is for screen readers; the placeholder repeats it unless given. */
  let { value = $bindable(''), label, class: extra, ...rest }: HTMLInputAttributes & { label: string } = $props()
</script>

<input
  placeholder={label}
  {...rest}
  bind:value
  aria-label={label}
  class={['control min-w-0 border border-ink/12 bg-paper px-2.5 placeholder:text-faded hover:border-ink/20 focus-visible:border-accent focus-visible:outline-1 focus-visible:outline-offset-0', extra]}
/>
