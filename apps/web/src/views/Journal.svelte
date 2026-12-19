<script lang="ts">
  import { Button } from '@recall/ui'
  import { account, type JournalRecord } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { actions, day, t, time } from '../lib/i18n.svelte'

  let records = $state<JournalRecord[]>([])
  let next = $state<string | null>(null)
  let loaded = $state(false)

  async function load() {
    try {
      const page = await account.journal(next)
      records.push(...page.records)
      next = page.next
    } catch (e) {
      app.fail(e)
    }
    loaded = true
  }
  void load()

  const days = $derived(Map.groupBy(records, (record) => day(record.at_ms)))

  function who({ who }: JournalRecord): string {
    if (who.source === 'link') return t('byLink')
    if (who.source === 'mcp') return t('byAi', { name: who.name })
    if (who.source === 'cli') return t('byCommand', { name: who.name })
    return who.name
  }

  const projectName = (id: string | undefined) => app.projects.find((project) => project.id === id)?.name ?? id
</script>

<main class="mx-auto max-w-2xl px-6 pb-24 pt-16 md:pt-12">
  <h1 class="text-3xl font-semibold tracking-tight">{t('journal')}</h1>
  {#each days as [name, items] (name)}
    <h2 class="mb-1 mt-8 font-medium">{name}</h2>
    <ul>
      {#each items as record (record.id)}
        <li class="flex gap-4 border-b border-ink/7 py-2 last:border-0">
          <time class="w-12 flex-none text-faded tabular-nums" datetime={new Date(record.at_ms).toISOString()}>{time(record.at_ms)}</time>
          <div class="min-w-0 flex-1 wrap-anywhere">
            <span class="font-medium">{who(record)}</span>
            {actions(record.action)}
            {#if record.page && record.project && record.action !== 'page_deleted'}
              <a class="text-link hover:underline" href={app.pageUrl(record.page, record.project)} onclick={(e) => app.follow(e)}>{record.subject || t('page')}</a>
            {:else}
              {record.subject}
            {/if}
            {#if record.detail}
              <span class="text-faded">{record.action.endsWith('_renamed') || record.action === 'folder_moved' ? t('was', { detail: record.detail }) : t('detail', { detail: app.detail(record.detail) })}</span>
            {/if}
          </div>
          {#if app.projects.length > 1 && record.project}
            <span class="max-w-24 flex-none sm:max-w-48 truncate text-faded">{projectName(record.project)}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/each}
  {#if loaded && !records.length}<p class="mt-6 text-faded">{t('journalEmpty')}</p>{/if}
  {#if next}<Button variant="soft" class="mt-6" onclick={load}>{t('older')}</Button>{/if}
</main>
