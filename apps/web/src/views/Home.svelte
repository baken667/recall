<script lang="ts">
  import { Button, ContextMenu, Icon } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import type { PageTitle } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import PageItems from './PageItems.svelte'

  let { oncreate, onsearch }: { oncreate: () => void; onsearch: () => void } = $props()
  const recent = $derived(app.recent)
  /** Before anything was opened, the beginning of the list is better than nothing. */
  const pages = $derived(recent.length ? recent : app.guest ? app.pages : app.pages.slice(0, 8))
  let clicked = $state.raw<PageTitle | null>(null)

  function find(element: Element): boolean {
    const id = element.closest<HTMLElement>('[data-page]')?.dataset.page
    clicked = pages.find((page) => page.id === id) ?? null
    return clicked !== null
  }
</script>

<main class="mx-auto max-w-xl px-6 pb-24 pt-20">
  {#if !app.guest && !app.project}
    <img src="/peek.svg" draggable="false" alt="" width="302" height="240" class="select-none mb-8 h-auto w-60" />
    <h1 class="text-2xl font-semibold">{t('noProjects')}</h1>
    <p class="mt-2 text-faded">{t('noProjectsHint')}</p>
  {:else if !app.pages.length}
    <img src="/peek.svg" draggable="false" alt="" width="302" height="240" class="select-none mb-8 h-auto w-60" />
    <h1 class="text-2xl font-semibold">{t('noPages')}</h1>
    {#if app.canManage}
      <p class="mb-5 mt-2 text-faded">{t('noPagesHint')}</p>
      <div class="flex flex-wrap gap-2">
        <Button variant="main" onclick={oncreate}><Icon name="plus" />{t('newPage')}</Button>
        <Button variant="soft" onclick={() => app.importMarkdown('')}><Icon name="upload" />{t('importMarkdown')}</Button>
      </div>
    {/if}
  {:else}
    <h1 class="text-3xl font-semibold tracking-tight wrap-anywhere">{app.project?.name ?? t('pages')}</h1>
    <div class="mt-5 flex flex-wrap gap-2">
      {#if app.canManage}
        <Button variant="main" onclick={oncreate}><Icon name="plus" />{t('newPage')}</Button>
      {/if}
      <Button variant="soft" onclick={onsearch}><Icon name="search" />{t('search')}</Button>
    </div>
    <!-- A guest has the same words in the heading above. -->
    <h2 class={['mb-1 mt-10 text-sm text-faded', !recent.length && app.guest && 'sr-only']}>{t(recent.length ? 'recent' : 'pages')}</h2>
    <ContextMenu onopen={find}>
      {#snippet area()}
      <ul class={['-mx-3', !recent.length && app.guest && 'mt-8']}>
        {#each pages as page (page.id)}
          <li data-page={page.id}>
            <a class="flex items-center gap-2.5 rounded-md px-3 py-1.5 hover:bg-ink/5 pointer-coarse:py-2.5" href={app.pageUrl(page.id)} onclick={(e) => app.follow(e)}>
              <span class="flex text-faded"><Icon name="page" /></span><span class="truncate">{page.title}</span>
              {#if page.folder}<span class="ml-auto max-w-2/5 flex-none truncate pl-2 text-sm text-faded">{page.folder.replaceAll('/', ' / ')}</span>{/if}
            </a>
          </li>
        {/each}
      </ul>
      {/snippet}
      {#if clicked}<PageItems page={clicked} />{/if}
    </ContextMenu>
  {/if}
</main>
