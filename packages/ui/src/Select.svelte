<script lang="ts" generics="T extends string">
  import { Select } from 'bits-ui'
  import Icon from './Icon.svelte'

  interface Props {
    value: T
    items: { value: T; label: string }[]
    label: string
    onchange?: (value: T) => void
    /** Without a frame, for places that are quiet on purpose. */
    plain?: boolean
  }
  let { value = $bindable(), items, label, onchange, plain = false }: Props = $props()
  const current = $derived(items.find((item) => item.value === value)?.label)
</script>

<Select.Root type="single" {items} bind:value={() => value as string, (next) => ((value = next as T), onchange?.(next as T))}>
  <Select.Trigger
    aria-label="{label}: {current}"
    class={['control inline-flex items-center justify-between gap-1.5 transition-colors', plain ? '-mr-2 px-2 text-faded hover:bg-ink/6 hover:text-ink' : 'bg-ink/7 px-2.5 hover:bg-ink/11']}
  >
    {current}<span class="flex text-faded"><Icon name="choose" /></span>
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      sideOffset={4}
      class="z-50 max-h-[min(20rem,var(--bits-select-content-available-height))] min-w-(--bits-select-anchor-width) popup overflow-y-auto p-1"
    >
      {#each items as item (item.value)}
        <Select.Item
          value={item.value}
          label={item.label}
          class="control flex cursor-pointer items-center justify-between gap-4 px-2 outline-none data-highlighted:bg-ink/8"
        >
          {#snippet children({ selected })}
            {item.label}{#if selected}<Icon name="check" />{/if}
          {/snippet}
        </Select.Item>
      {/each}
    </Select.Content>
  </Select.Portal>
</Select.Root>
