<!--
  Suggestions next to the cursor. The focus stays in the text, which is why this is not a menu
  from bits-ui: the owner of the text passes its keys to `onkey`.
-->
<script lang="ts" generics="T extends { label: string; sign?: string; icon?: IconName }">
  import Icon, { type IconName } from './Icon.svelte'
  import { fade } from './motion'

  interface Props {
    items: T[]
    label: string
    style: string
    onpick: (item: T) => void
    ondismiss: () => void
  }
  let { items, label, style, onpick, ondismiss }: Props = $props()
  const id = $props.id()
  let chosen = $state(0)
  const active = $derived(Math.min(chosen, items.length - 1))

  /** True if the key was for the list. */
  export function onkey(event: KeyboardEvent): boolean {
    if (event.isComposing) return false
    if (event.key === 'ArrowDown') chosen = (active + 1) % items.length
    else if (event.key === 'ArrowUp') chosen = (active + items.length - 1) % items.length
    else if (event.key === 'Enter' || event.key === 'Tab') onpick(items[active]!)
    else if (event.key === 'Escape') ondismiss()
    else {
      chosen = 0
      return false
    }
    document.getElementById(`${id}-${chosen}`)?.scrollIntoView({ block: 'nearest' })
    return true
  }
</script>

<ul
  role="listbox"
  aria-label={label}
  class="popup fixed z-30 max-h-80 w-60 overflow-y-auto p-1"
  {style}
  out:fade
>
  {#each items as item, i (item.label)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <li
      id="{id}-{i}"
      role="option"
      aria-selected={i === active}
      onmousedown={(e) => e.preventDefault()}
      onmousemove={() => (chosen = i)}
      onclick={() => onpick(item)}
      class={['control flex cursor-pointer items-center justify-between gap-3 px-2', i === active && 'bg-ink/8']}
    >
      <span class="flex min-w-0 items-center gap-2.5">
        {#if item.icon}<span class="flex text-faded"><Icon name={item.icon} /></span>{/if}
        <span class="truncate">{item.label}</span>
      </span>
      {#if item.sign}<span class="font-mono text-xs text-faded">{item.sign}</span>{/if}
    </li>
  {/each}
</ul>
