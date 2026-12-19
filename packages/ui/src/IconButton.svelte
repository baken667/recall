<!-- A button without text: the label is read aloud and shown on hover. -->
<script lang="ts">
  import { Tooltip } from 'bits-ui'
  import Button from './Button.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import Kbd from './Kbd.svelte'
  import type { ButtonProps } from './types'

  let { icon, label, keys, ...rest }: ButtonProps & { icon: IconName; label: string; keys?: string } = $props()
</script>

<Tooltip.Root>
  <Tooltip.Trigger>
    {#snippet child({ props })}
      <Button {...props} {...rest} size="icon" aria-label={label}><Icon name={icon} /></Button>
    {/snippet}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content sideOffset={6} class="popup z-50 flex items-center gap-2 rounded-md! px-2 py-1 text-xs">
      {label}{#if keys}<Kbd {keys} />{/if}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
