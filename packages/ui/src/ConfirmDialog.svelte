<!-- Asks before something that cannot be undone. -->
<script lang="ts">
  import { AlertDialog } from 'bits-ui'
  import Button from './Button.svelte'

  interface Props {
    open: boolean
    title: string
    /** The same words as on the button that opened the dialog. */
    action: string
    cancel: string
    onconfirm: () => void
  }
  let { open = $bindable(), title, action, cancel, onconfirm }: Props = $props()
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="scrim z-40" />
    <AlertDialog.Content
      class="fixed left-1/2 top-1/2 z-40 w-[min(22rem,calc(100vw-2rem))] -translate-1/2 popup popup-window p-4"
    >
      <AlertDialog.Title class="text-pretty leading-normal">{title}</AlertDialog.Title>
      <div class="mt-4 flex flex-wrap justify-end gap-2">
        <AlertDialog.Cancel>
          {#snippet child({ props })}<Button {...props} variant="soft">{cancel}</Button>{/snippet}
        </AlertDialog.Cancel>
        <AlertDialog.Action onclick={() => ((open = false), onconfirm())}>
          {#snippet child({ props })}<Button {...props} variant="dangerMain">{action}</Button>{/snippet}
        </AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
