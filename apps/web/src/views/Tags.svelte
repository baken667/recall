<!-- All tags of the project, and pages with the chosen one. -->
<script lang="ts">
  import { Button, ContextMenu, Icon, IconButton } from '@recall/ui'
  import type { PageTitle } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'
  import { hasTag, tagsOf } from '../lib/tags'
  import NameDialog from './NameDialog.svelte'
  import PageItems from './PageItems.svelte'

  let { tag }: { tag?: string } = $props()
  const tags = $derived(tagsOf(app.pages))
  const current = $derived(tags.find(({ name }) => name.toLowerCase() === tag?.toLowerCase()))
  const pages = $derived(tag ? app.pages.filter((page) => hasTag(page, tag)) : [])
  let renaming = $state(false)
  let clicked = $state.raw<PageTitle | null>(null)

  // The AI or another person could add some meanwhile.
  void app.refresh().catch(() => {})

  function find(element: Element): boolean {
    const id = element.closest<HTMLElement>('[data-page]')?.dataset.page
    clicked = pages.find((page) => page.id === id) ?? null
    return clicked !== null
  }

  async function rename(name: string) {
    const to = name.trim().replace(/^#/, '')
    await app.content.renameTag(tag!, to)
    await app.refresh()
    app.openTag(to)
  }
</script>

<main class="mx-auto max-w-xl px-6 pb-24 pt-20">
  <h1 class="text-3xl font-semibold tracking-tight">{t('tags')}</h1>
  {#if !tags.length}
    <p class="mt-3 max-w-96 text-pretty text-faded">{t('noTags')}</p>
  {:else}
    <ul class="mt-5 flex flex-wrap gap-1.5">
      {#each tags as { name, pages } (name.toLowerCase())}
        {const on = $derived(name.toLowerCase() === current?.name.toLowerCase())}
        <li class="max-w-full">
          <!-- The chosen one leads back to all. -->
          <a
            href={app.tagUrl(on ? undefined : name)}
            onclick={(e) => app.follow(e)}
            aria-current={on ? 'true' : undefined}
            class={['flex h-7 items-center gap-1.5 rounded-full px-2.5 pointer-coarse:h-9', on ? 'bg-ink text-paper' : 'bg-ink/6 hover:bg-ink/11']}
          >
            <span class="truncate"><span class={on ? 'opacity-60' : 'text-faded'}>#</span>{name}</span>
            <span class={['text-xs tabular-nums', on ? 'opacity-70' : 'text-faded']}>{pages}</span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}

  {#if tag}
    <div class="mb-1 mt-10 flex h-8 items-center gap-1">
      <h2 class="min-w-0 truncate font-medium">#{current?.name ?? tag}</h2>
      {#if current && app.canManage}
        <IconButton icon="pencil" label={t('renameTag')} class="text-faded" onclick={() => (renaming = true)} />
      {/if}
    </div>
    <ContextMenu onopen={find}>
      {#snippet area()}
        <ul class="-mx-3">
          {#each pages as page (page.id)}
            <li data-page={page.id}>
              <a class="flex items-center gap-2.5 rounded-md px-3 py-1.5 hover:bg-ink/5 pointer-coarse:py-2.5" href={app.pageUrl(page.id)} onclick={(e) => app.follow(e)}>
                <span class="flex text-faded"><Icon name="page" /></span><span class="truncate">{page.title}</span>
                {#if page.folder}<span class="ml-auto max-w-2/5 flex-none truncate pl-2 text-sm text-faded">{page.folder.replaceAll('/', ' / ')}</span>{/if}
              </a>
            </li>
          {:else}
            <li class="px-3 text-faded">{t('noTagged')}</li>
          {/each}
        </ul>
      {/snippet}
      {#if clicked}<PageItems page={clicked} />{/if}
    </ContextMenu>
    {#if pages.length}
      <Button variant="soft" class="mt-4" onclick={() => app.openSearch(`#${current?.name ?? tag} `)}><Icon name="search" />{t('searchTagged')}</Button>
    {/if}
  {/if}
</main>

<NameDialog
  bind:open={renaming}
  title={t('renameTag')}
  description={t('renameTagHint')}
  label={t('tagName')}
  value={current?.name ?? ''}
  action={t('rename')}
  maxlength={100}
  onsave={rename}
/>
