<!-- Opens on a right click or a long press anywhere inside `area`. -->
<script lang="ts">
  import { ContextMenu } from 'bits-ui'
  import type { Snippet } from 'svelte'

  interface Props {
    /** Says what was clicked. `false` leaves the menu of the browser. */
    onopen: (target: Element) => boolean
    class?: string
    area: Snippet
    /** `MenuItem`s. */
    children: Snippet
  }
  let { onopen, class: extra, area, children }: Props = $props()

  function check(event: MouseEvent) {
    if (!onopen(event.target as Element)) event.stopPropagation()
  }
  /** A long press has to be stopped earlier, before the menu starts to wait. */
  function press(event: PointerEvent) {
    if (event.pointerType !== 'mouse') check(event)
  }
</script>

<ContextMenu.Root>
  <ContextMenu.Trigger class={extra}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="min-h-full" oncontextmenu={check} onpointerdown={press}>{@render area()}</div>
  </ContextMenu.Trigger>
  <ContextMenu.Portal>
    <ContextMenu.Content class="popup z-50 min-w-52 max-w-80 p-1">
      {@render children()}
    </ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
