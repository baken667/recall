<script lang="ts">
  import { CommandDialog, CommandItem, Icon, Kbd, type IconName } from '@recall/ui'
  import { available, keysOf } from '../lib/actions'
  import type { Found, PageTitle } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { names, t, type Key } from '../lib/i18n.svelte'
  import { matching, tagsOf } from '../lib/tags'
  import { around, pieces, plain } from '../lib/snippet'

  let { open = $bindable() }: { open: boolean } = $props()
  let query = $state('')
  let found = $state<Found[] | null>(null)
  let run = 0

  // Not when it closes: the results stay in the window until it is gone.
  $effect.pre(() => {
    if (open) {
      query = app.searchFor
      found = null
    }
  })

  $effect(() => {
    const words = query.trim()
    const mine = ++run
    if (!open) return
    if (!words) {
      found = null
      return
    }
    const timer = setTimeout(async () => {
      try {
        const result = await app.content.search(words)
        if (mine === run) found = result
      } catch (e) {
        if (mine === run) app.fail(e)
      }
    }, 120)
    return () => clearTimeout(timer)
  })

  interface Command {
    key: Key
    icon: IconName
    run: () => unknown
  }
  const section = (key: Key, icon: IconName, id: string = key): Command => ({ key, icon, run: () => app.openSettings(id) })
  const commands = $derived<Command[]>([
    ...available().filter((action) => action.key !== 'search'),
    section('theme', 'palette', 'appearance'),
    section('appearance', 'palette'),
    section('editor', 'type'),
    ...(app.me ? [section('connect', 'ai')] : []),
    ...(app.isAdmin ? [{ key: 'importProject', icon: 'upload', run: () => app.importProject() } satisfies Command] : []),
    ...(app.isAdmin && app.me?.accounts ? [section('people', 'people')] : []),
    section('about', 'info'),
    section('legal', 'legal'),
  ])
  /** By the beginning of any word of the name, in either language. */
  const matched = $derived.by(() => {
    const words = query.trim().toLowerCase()
    return words ? commands.filter((command) => ` ${names(command.key)}`.includes(` ${words}`)).slice(0, 4) : []
  })

  /** By the beginning of any word of the title: the search knows whole words only. */
  const titled = $derived.by(() => {
    const words = query.trim().toLowerCase()
    if (!words || words.startsWith('#')) return []
    return app.pages.filter((page) => ` ${page.title.toLowerCase()}`.includes(` ${words}`)).slice(0, 5)
  })
  const rest = $derived((found ?? []).filter((item) => titled.every((page) => page.id !== item.id)))
  /** While the last word is a tag that is not finished. */
  const tags = $derived.by(() => {
    const [, typed] = /(?:^|\s)#(\S*)$/.exec(query) ?? []
    return typed === undefined ? [] : matching(tagsOf(app.pages), typed).slice(0, 6)
  })
  const nothing = $derived(found && !rest.length && !matched.length && !titled.length && !tags.length)

  function pick(page: Pick<PageTitle, 'id'>) {
    open = false
    app.openPage(page.id)
  }

  async function create() {
    const page = await app.create(query.trim())
    if (page) pick(page)
  }
</script>

<CommandDialog bind:open bind:query label={t('search')} placeholder={t('searchPlaceholder')} children={found || matched.length || titled.length || tags.length ? results : app.recent.length ? recent : undefined} />

{#snippet results()}
  {#each tags as tag (tag.name)}
    <CommandItem value="tag {tag.name}" onselect={() => ((open = false), app.openTag(tag.name))}>
      <span class="flex items-center gap-2.5">
        <span class="flex text-faded"><Icon name="tag" /></span><span class="flex-1 truncate">{tag.name}</span>
        <span class="text-sm text-faded tabular-nums">{tag.pages}</span>
      </span>
    </CommandItem>
  {/each}
  {#each titled as page (page.id)}
    <CommandItem value="page {page.id}" onselect={() => pick(page)}>
      <span class="flex items-center gap-2.5"><span class="flex text-faded"><Icon name="page" /></span><span class="truncate font-medium">{page.title}</span></span>
    </CommandItem>
  {/each}
  {#each matched as command (command.key)}
    <CommandItem value="command {command.key}" onselect={() => ((open = false), command.run())}>
      <span class="flex items-center gap-2.5">
        <span class="flex text-faded"><Icon name={command.icon} /></span><span class="flex-1 truncate">{t(command.key)}</span>
        {#if keysOf(command.key)}<Kbd keys={keysOf(command.key)} />{/if}
      </span>
    </CommandItem>
  {/each}
  {#each rest as item, i (i)}
    <CommandItem value={String(i)} onselect={() => pick(item)}>
      <div class="font-medium">
        {item.title}{#if item.path}<span class="font-normal text-faded">{` › ${item.path}`}</span>{/if}
      </div>
      <p class="line-clamp-2 text-sm text-faded">
        {#each pieces(around(plain(item.text), query), query) as piece, n (n)}{#if n % 2}<mark class="text-ink">{piece}</mark>{:else}{piece}{/if}{/each}
      </p>
    </CommandItem>
  {/each}
  {#if nothing}<p class="px-2.5 py-2 text-faded">{t('nothingFound')}</p>{/if}
  {#if app.canManage && found && query.trim() && !/[[\]|#]/.test(query) && !app.find(query)}
    <CommandItem value="create" onselect={create}>
      <span class="flex items-center gap-2"><Icon name="plus" /><span class="truncate">{t('createPage', { title: query.trim() })}</span></span>
    </CommandItem>
  {/if}
{/snippet}

{#snippet recent()}
  <p class="px-2.5 pb-1 pt-1 text-xs text-faded">{t('recent')}</p>
  {#each app.recent as page (page.id)}
    <CommandItem value={page.id} onselect={() => pick(page)}><span class="flex items-center gap-2.5"><span class="flex text-faded"><Icon name="page" /></span><span class="truncate">{page.title}</span></span></CommandItem>
  {/each}
{/snippet}
