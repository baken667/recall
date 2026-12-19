<!--
  A large window over the application with its own sections, for settings. On a narrow screen
  it takes all of it and shows first the list, then the chosen section.
-->
<script module lang="ts">
  import type { IconName } from './Icon.svelte'

  export interface Panel {
    id: string
    label: string
    icon: IconName
  }
  export interface PanelGroup {
    label: string
    items: Panel[]
  }
</script>

<script lang="ts">
  import { Dialog } from 'bits-ui'
  import type { Snippet } from 'svelte'
  import Button from './Button.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    open: boolean
    title: string
    groups: PanelGroup[]
    /** The section on the right. */
    current: string
    /** Nothing is chosen yet: a narrow screen shows the list. */
    listing: boolean
    onselect: (id: string) => void
    /** Back to the list on a narrow screen. */
    onback: () => void
    closeLabel: string
    backLabel: string
    children: Snippet
  }
  let { open = $bindable(), title, groups, current, listing, onselect, onback, closeLabel, backLabel, children }: Props = $props()
  let content = $state<HTMLElement | null>(null)
  let body = $state<HTMLElement>()
  const heading = $derived(groups.flatMap((group) => group.items).find((item) => item.id === current)?.label ?? title)

  $effect(() => {
    void current
    body?.scrollTo(0, 0)
  })
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim z-40" />
    <Dialog.Content
      bind:ref={content}
      onOpenAutoFocus={(event) => (event.preventDefault(), content?.focus())}
      class="fixed inset-0 z-40 flex popup popup-window overflow-hidden bg-paper! max-md:rounded-none! max-md:border-0! md:inset-auto md:left-1/2 md:top-1/2 md:h-[min(38rem,calc(100dvh-4rem))] md:w-[min(54rem,calc(100vw-4rem))] md:-translate-1/2"
    >
      <Dialog.Title class="sr-only">{title}</Dialog.Title>
      <nav
        aria-label={title}
        class={['w-full flex-none overflow-y-auto bg-shelf px-2.5 pb-4 pt-3 md:block md:w-58 md:border-r md:border-ink/7', !listing && 'max-md:hidden']}
      >
        <div class="flex h-9 items-center px-2 text-lg font-semibold md:hidden">{title}</div>
        {#each groups as group (group.label)}
          <div class="truncate px-2 pb-1 pt-4 text-xs text-faded md:first-of-type:pt-0.5">{group.label}</div>
          <ul>
            {#each group.items as item (item.id)}
              <li>
                <button
                  type="button"
                  onclick={() => onselect(item.id)}
                  aria-current={item.id === current ? 'true' : undefined}
                  class={[
                    'flex mb-0.5 h-11 w-full items-center gap-2 rounded-md px-2 text-left -outline-offset-2! transition-colors md:h-7.5',
                    item.id === current ? 'md:bg-ink/9' : 'hover:bg-ink/5',
                  ]}
                >
                  <span class="flex text-faded"><Icon name={item.icon} /></span>
                  <span class="min-w-0 flex-1 truncate">{item.label}</span>
                  <span class="text-faded md:hidden"><Icon name="right" /></span>
                </button>
              </li>
            {/each}
          </ul>
        {/each}
      </nav>
      <section class={['min-w-0 flex-1 flex-col md:flex', listing ? 'hidden' : 'flex']} aria-label={heading}>
        <header class="flex h-12 flex-none items-center gap-1 pl-3 pr-14 md:pl-5">
          <Button size="icon" class="md:hidden" aria-label={backLabel} onclick={onback}><Icon name="back" /></Button>
          <h2 class="truncate text-lg font-semibold tracking-tight">{heading}</h2>
        </header>
        <div bind:this={body} class="min-h-0 flex-1 overflow-y-auto px-4 pb-6 pt-1 md:px-5">{@render children()}</div>
      </section>
      <Dialog.Close>
        {#snippet child({ props })}
          <div class="absolute right-2.5 top-0 flex h-12 items-center">
            <Button {...props} size="icon" class="text-faded" aria-label={closeLabel}><Icon name="close" /></Button>
          </div>
        {/snippet}
      </Dialog.Close>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
