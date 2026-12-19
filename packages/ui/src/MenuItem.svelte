<script lang="ts">
  import { DropdownMenu } from 'bits-ui'
  import type { Snippet } from 'svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import Kbd from './Kbd.svelte'

  interface Props {
    onselect: () => void
    icon?: IconName
    /** The one in use now. */
    current?: boolean
    danger?: boolean
    /** A shortcut, such as `mod+k`. */
    keys?: string
    children: Snippet
  }
  let { onselect, icon, current = false, danger = false, keys, children }: Props = $props()
</script>

<DropdownMenu.Item
  onSelect={onselect}
  aria-current={current || undefined}
  class={['control flex cursor-pointer items-center gap-2 px-2 outline-none data-highlighted:bg-ink/8', danger && 'text-alarm']}
>
  {#if icon}<span class={['flex', !danger && 'text-faded']}><Icon name={icon} /></span>{/if}
  <span class="truncate">{@render children()}</span>
  {#if keys}<span class="ml-auto pl-4"><Kbd {keys} /></span>{/if}
  {#if current}<span class="ml-auto pl-4"><Icon name="check" /></span>{/if}
</DropdownMenu.Item>
