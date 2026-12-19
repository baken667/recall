<script lang="ts">
  import { Button, Select } from '@recall/ui'
  import { account, type Share } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { date, t } from '../lib/i18n.svelte'

  let { project, page }: { project: string; page: string | null } = $props()
  let shares = $state<Share[] | null>(null)
  let mode = $state<'view' | 'edit'>('view')
  let days = $state<'7' | '30' | '0'>('30')

  const load = async () => (shares = await account.shares(project, page))
  load().catch((e) => app.fail(e))

  const url = (token: string) => `${location.origin}/s/${token}`

  async function act(work: () => Promise<unknown>) {
    try {
      await work()
      await load()
    } catch (e) {
      app.fail(e)
    }
  }

  function create(event: SubmitEvent) {
    event.preventDefault()
    void act(async () => app.copy(url((await account.share(project, page, mode === 'edit', Number(days) || null)).token)))
  }
</script>

<form class="flex flex-wrap gap-2" onsubmit={create}>
  {#if page}
    <Select
      label={t('access')}
      items={[
        { value: 'view', label: t('canView') },
        { value: 'edit', label: t('canEdit') },
      ]}
      bind:value={mode}
    />
  {/if}
  <Select
    label={t('lifetime')}
    items={[
      { value: '7', label: t('days', { n: 7 }) },
      { value: '30', label: t('days', { n: 30 }) },
      { value: '0', label: t('forever') },
    ]}
    bind:value={days}
  />
  <Button variant="main" type="submit">{t('createLink')}</Button>
</form>
{#if shares?.length}
  <ul class="mt-4">
    {#each shares as share (share.token)}
      <li class="flex flex-wrap items-center gap-x-1 border-t border-ink/7 py-1.5 first:border-0">
        <span class="min-w-0 flex-1 basis-40">
          {share.edit ? t('canEdit') : t('canView')}, {share.expires_ms ? t('until', { date: date(share.expires_ms) }) : t('forever').toLowerCase()}
        </span>
        <Button onclick={() => app.copy(url(share.token))}>{t('copy')}</Button>
        <Button onclick={() => act(() => account.removeShare(share.token))}>{t('remove')}</Button>
      </li>
    {/each}
  </ul>
{:else if shares && page}
  <p class="mt-4 text-faded">{t('shareNone')}</p>
{/if}
