<script lang="ts">
  import { Button, Icon } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'

  /** `link` is for guests whose link stopped working: there is nowhere to send them. */
  let { link = false }: { link?: boolean } = $props()
</script>

<svelte:head><title>{t(link ? 'linkGone' : 'notFoundTitle')}</title></svelte:head>

<main class="mx-auto max-w-2xl px-6 py-24">
  <img src="/peek.svg" draggable="false" alt="" width="302" height="240" class="select-none mb-8 h-auto w-60" />
  <p class="font-medium text-faded">404</p>
  <h1 class="text-3xl font-semibold tracking-tight">{t(link ? 'linkGone' : 'notFoundTitle')}</h1>
  <p class="mt-2 max-w-md text-pretty text-faded">{t(link ? 'linkGoneHint' : 'notFoundAddress')}</p>
  {#if !link}
    <Button variant="main" class="mt-6" onclick={() => app.home()}><Icon name="back" />{t('goHome')}</Button>
  {/if}
</main>
