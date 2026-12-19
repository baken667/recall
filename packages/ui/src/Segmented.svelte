<!-- A choice between a few short options that are all worth seeing. -->
<script lang="ts" generics="T extends string">
  import { RadioGroup } from 'bits-ui'
  import Icon, { type IconName } from './Icon.svelte'

  interface Props {
    value: T
    items: { value: T; label: string; icon?: IconName }[]
    label: string
    onchange?: (value: T) => void
  }
  let { value = $bindable(), items, label, onchange }: Props = $props()
</script>

<RadioGroup.Root
  aria-label={label}
  orientation="horizontal"
  bind:value={() => value as string, (next) => ((value = next as T), onchange?.(next as T))}
  class="inline-flex max-w-full flex-wrap rounded-lg bg-ink/6 p-0.5"
>
  {#each items as item (item.value)}
    <RadioGroup.Item
      value={item.value}
      class="inline-flex h-6.5 items-center gap-1.5 rounded-md px-2.5 text-sm text-faded transition-colors hover:text-ink data-[state=checked]:bg-thumb data-[state=checked]:text-ink data-[state=checked]:shadow-xs pointer-coarse:h-9"
    >
      {#if item.icon}<Icon name={item.icon} />{/if}{item.label}
    </RadioGroup.Item>
  {/each}
</RadioGroup.Root>
