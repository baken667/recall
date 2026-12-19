<!-- Asks for a star once in the life of an account, and only those who keep coming back. -->
<script lang="ts">
  import { Button, Icon, IconButton, fade } from '@recall/ui'
  import { onMount } from 'svelte'
  import { app } from '../lib/app.svelte'
  import { github, isRegular } from '../lib/github'
  import { t } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'

  /** Let people begin what they came for. */
  const DELAY = 20_000
  let ready = $state(false)
  const shown = $derived(ready && !settings.value.starAsked && app.panel === null && !app.asking && !app.searching)

  onMount(() => {
    if (!isRegular()) return
    const timer = setTimeout(() => (ready = true), DELAY)
    return () => clearTimeout(timer)
  })

  const done = () => settings.set({ starAsked: true })
</script>

{#if shown}
  <aside
    aria-label={t('starTitle')}
    out:fade
    class="popup popup-window fixed bottom-4 right-4 z-20 flex w-92 max-w-[calc(100vw-2rem)] gap-3.5 p-4 print:hidden"
  >
    <img src="/icon.svg" draggable="false" alt="" width="40" height="40" class="size-10 flex-none select-none" />
    <div class="min-w-0">
      <p class="pr-6 font-semibold">{t('starTitle')}</p>
      <p class="mt-1 text-pretty text-faded">{t('starText')}</p>
      <div class="mt-3 flex flex-wrap gap-2">
        <Button variant="main" href={github.repo} target="_blank" rel="noreferrer" onclick={done}><Icon name="star" />{t('star')}</Button>
        <Button onclick={done}>{t('noThanks')}</Button>
      </div>
    </div>
    <IconButton icon="close" label={t('close')} class="absolute! right-2 top-2 text-faded" onclick={done} />
  </aside>
{/if}
