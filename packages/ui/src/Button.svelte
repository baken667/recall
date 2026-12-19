<script lang="ts">
  import { Button } from 'bits-ui'
  import type { ButtonProps } from './types'

  let { variant = 'quiet', size = 'normal', class: extra, children, ...rest }: ButtonProps = $props()

  const variants = {
    quiet: 'hover:bg-ink/6 active:bg-ink/10 aria-[current=page]:bg-ink/9',
    main: 'bg-ink font-medium text-paper hover:bg-ink/85',
    soft: 'bg-ink/7 hover:bg-ink/11 active:bg-ink/14',
    danger: 'bg-ink/7 text-alarm hover:bg-alarm hover:text-paper',
    dangerMain: 'bg-alarm font-medium text-paper hover:bg-alarm/88',
  }
  const sizes = { normal: 'px-3', icon: 'control-square' }
</script>

<Button.Root
  type={rest.href ? undefined : 'button'}
  {...rest as Record<string, unknown>}
  class={[
    'control inline-flex flex-none select-none items-center justify-center gap-1.5 whitespace-nowrap transition-colors duration-100 disabled:pointer-events-none disabled:opacity-40',
    variants[variant],
    sizes[size],
    extra,
  ]}
>
  {@render children?.()}
</Button.Root>
