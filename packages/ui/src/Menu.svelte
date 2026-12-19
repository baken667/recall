<script lang="ts">
  import { DropdownMenu } from 'bits-ui'
  import type { Snippet } from 'svelte'

  interface Props {
    /** What the button says aloud. */
    label: string
    class?: string
    trigger: Snippet
    /** `MenuItem`s. */
    children: Snippet
  }
  let { label, class: extra, trigger, children }: Props = $props()
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger aria-label={label} class={['control inline-flex items-center gap-2 px-2 transition-colors hover:bg-ink/6 data-[state=open]:bg-ink/9', extra]}>
    {@render trigger()}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      align="start"
      sideOffset={4}
      class="z-50 max-h-(--bits-dropdown-menu-content-available-height) popup min-w-52 max-w-80 overflow-y-auto p-1"
    >
      {@render children()}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
