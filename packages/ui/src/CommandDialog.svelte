<!-- A search field with results to walk through from the keyboard. The caller finds the results. -->
<script lang="ts">
  import { Command, Dialog } from 'bits-ui'
  import type { Snippet } from 'svelte'

  interface Props {
    open: boolean
    query: string
    label: string
    placeholder: string
    /** `CommandItem`s, or nothing before there is something to show. */
    children?: Snippet
  }
  let { open = $bindable(), query = $bindable(), label, placeholder, children }: Props = $props()
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim z-40" />
    <Dialog.Content
      class="fixed left-1/2 top-[12vh] z-40 w-[min(36rem,calc(100vw-2rem))] -translate-x-1/2 popup popup-window overflow-hidden"
    >
      <Dialog.Title class="sr-only">{label}</Dialog.Title>
      <Command.Root shouldFilter={false} loop vimBindings={false} {label}>
        <Command.Input
          bind:value={query}
          {placeholder}
          class="h-11 w-full bg-transparent px-4 text-lg outline-none placeholder:text-faded"
        />
        <Command.List class="max-h-[60vh] overflow-y-auto">
          <Command.Viewport class={children && 'border-t border-ink/8 p-1.5'}>{@render children?.()}</Command.Viewport>
        </Command.List>
      </Command.Root>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
