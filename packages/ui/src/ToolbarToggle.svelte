<script lang="ts">
  import { Toolbar } from 'bits-ui'
  import type { Snippet } from 'svelte'

  interface Props {
    label: string
    pressed: boolean
    onclick: () => void
    class?: string
    children: Snippet
  }
  let { label, pressed, onclick, class: extra, children }: Props = $props()
</script>

<!-- A press must not take the selection away from the text. -->
<Toolbar.Button
  aria-label={label}
  aria-pressed={pressed}
  title={label}
  {onclick}
  onmousedown={(e) => e.preventDefault()}
  class={['control control-square inline-flex items-center justify-center', pressed ? 'bg-ink/12' : 'text-faded hover:bg-ink/6 hover:text-ink', extra]}
>
  {@render children()}
</Toolbar.Button>
