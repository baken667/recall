<script lang="ts">
  import { Dialog } from 'bits-ui'
  import type { Snippet } from 'svelte'
  import Button from './Button.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    open: boolean
    title: string
    description?: string
    closeLabel: string
    children: Snippet
  }
  let { open = $bindable(), title, description, closeLabel, children }: Props = $props()
  let content = $state<HTMLElement | null>(null)

  /** Starts at the text field if there is one, and never at the close button. */
  function focusField(event: Event) {
    event.preventDefault()
    const field = content?.querySelector<HTMLInputElement>('input:not([type=radio], [type=checkbox])')
    ;(field ?? content)?.focus()
    field?.select()
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim z-40" />
    <Dialog.Content
      bind:ref={content}
      onOpenAutoFocus={focusField}
      class="fixed left-1/2 top-1/2 z-40 max-h-[calc(100dvh-2rem)] w-[min(28rem,calc(100vw-2rem))] -translate-1/2 overflow-y-auto popup popup-window p-4"
    >
      <div class="flex items-center justify-between gap-4">
        <Dialog.Title class="text-lg font-semibold tracking-tight">{title}</Dialog.Title>
        <Dialog.Close>
          {#snippet child({ props })}
            <Button {...props} size="icon" class="-mr-1.5 -mt-1.5 text-faded" aria-label={closeLabel}><Icon name="close" /></Button>
          {/snippet}
        </Dialog.Close>
      </div>
      {#if description}<Dialog.Description class="mt-0.5 text-sm text-faded">{description}</Dialog.Description>{/if}
      <div class="mt-4">{@render children()}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
