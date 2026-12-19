<!-- Open to everyone, signed in or not. -->
<script lang="ts">
  import { account, type About } from '../../lib/api'
  import { t } from '../../lib/i18n.svelte'

  let about = $state<About | null>(null)
  account.about().then(
    (found) => (about = found),
    () => {},
  )
</script>

<div class="flex flex-col items-center px-2 py-4 text-center">
  <img src="/body.svg" draggable="false" alt="" width="196" height="222" class="select-none h-auto w-28" />
  <div class="mt-4 text-2xl font-semibold tracking-tight">Recall</div>
  <p class="mt-1">{t('aboutRecall')}</p>
  <p class="mt-1 h-5 text-sm text-faded">{about ? t('version', { version: about.version }) : ''}</p>
  <p class="mt-4 max-w-sm text-pretty text-faded">{t('aboutWhat')}</p>
</div>
