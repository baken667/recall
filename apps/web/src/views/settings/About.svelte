<!-- Open to everyone, signed in or not. -->
<script lang="ts">
  import { Button, Icon, type IconName } from '@recall/ui'
  import { account, type About } from '../../lib/api'
  import { github } from '../../lib/github'
  import { t, type Key } from '../../lib/i18n.svelte'

  let about = $state<About | null>(null)
  account.about().then(
    (found) => (about = found),
    () => {},
  )

  const links: [Key, IconName, string][] = [
    ['sourceCode', 'code', github.repo],
    ['whatsNew', 'clock', github.releases],
    ['reportProblem', 'bug', github.issues],
  ]
</script>

<div class="flex flex-col items-center px-2 py-4 text-center">
  <img src="/body.svg" draggable="false" alt="" width="196" height="222" class="select-none h-auto w-28" />
  <div class="mt-4 text-2xl font-semibold tracking-tight">Recall</div>
  <p class="mt-1">{t('aboutRecall')}</p>
  <p class="mt-1 h-5 text-sm text-faded">{about ? t('version', { version: about.version }) : ''}</p>
  <p class="mt-4 max-w-sm text-pretty text-faded">{t('aboutWhat')}</p>
  <Button variant="main" class="mt-6" href={github.repo} target="_blank" rel="noreferrer"><Icon name="star" />{t('star')}</Button>
  <div class="mt-3 flex flex-wrap justify-center gap-1">
    {#each links as [key, icon, href] (key)}
      <Button class="text-faded" {href} target="_blank" rel="noreferrer"><Icon name={icon} />{t(key)}</Button>
    {/each}
  </div>
  <p class="mt-5 text-sm text-faded">
    {t('madeBy')} <a class="text-link hover:underline" href={github.author} target="_blank" rel="noreferrer">baken667</a>
  </p>
</div>
