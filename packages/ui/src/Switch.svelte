<script lang="ts">
  import { Switch } from 'bits-ui'

  interface Props {
    checked: boolean
    label: string
    onchange?: (checked: boolean) => void
  }
  let { checked = $bindable(), label, onchange }: Props = $props()
</script>

<Switch.Root
  bind:checked={() => checked, (next) => ((checked = next), onchange?.(next))}
  aria-label={label}
  class="inline-flex h-4.5 w-8 flex-none items-center rounded-full bg-ink/22 p-0.5 transition-colors data-[state=checked]:bg-accent motion-reduce:transition-none"
>
  <Switch.Thumb class="size-3.5 rounded-full bg-white shadow-sm transition-transform data-[state=checked]:translate-x-3.5 motion-reduce:transition-none" />
</Switch.Root>
