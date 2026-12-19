<!-- Folders and pages. Things can be dragged, or moved from a menu. -->
<script lang="ts">
  import { ContextMenu, Icon, IconButton, Menu, unfold } from '@recall/ui'
  import { tick, untrack } from 'svelte'
  import type { PageTitle } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { inside, nameOf, parentOf, rows, type Row } from '../lib/folders'
  import { t } from '../lib/i18n.svelte'
  import FolderItems from './FolderItems.svelte'
  import PageItems from './PageItems.svelte'

  let { oncreate, onpick }: { oncreate: (folder: string) => void; onpick: () => void } = $props()
  const current = $derived(app.view.name === 'page' ? app.view.id : null)
  const list = $derived(rows(app.folders, app.pages, new Set(app.open)))
  let clicked = $state.raw<Row | null>(null)
  let dragged = $state.raw<Row | null>(null)
  /** The folder under the pointer while something is dragged. */
  let over = $state<string | null>(null)

  const actions = 'size-6.5! flex-none text-faded pointer-coarse:size-9! justify-center px-0! opacity-0 -outline-offset-2! focus-visible:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100 pointer-coarse:opacity-100'
  const id = (row: Row) => (row.kind === 'page' ? row.page.id : `/${row.path}`)
  const indent = (depth: number) => `padding-left:${0.375 + depth * 1}rem`

  // The open page must be visible in the list, wherever it was opened from. After that its folder
  // can be closed like any other.
  const home = $derived(app.pages.find((page) => page.id === current)?.folder)
  $effect(() => {
    void current
    const folder = home
    if (folder) untrack(() => app.reveal(folder))
  })

  /** Where a thing lands when it is dropped on the row. */
  const target = (row: Row) => (row.kind === 'folder' ? row.path : row.page.folder)

  function fits(folder: string): boolean {
    if (!dragged) return false
    if (dragged.kind === 'page') return dragged.page.folder !== folder
    return parentOf(dragged.path) !== folder && folder !== dragged.path && !folder.startsWith(`${dragged.path}/`)
  }

  function dragover(event: DragEvent, folder: string) {
    event.stopPropagation()
    over = fits(folder) ? folder : null
    if (over !== null) event.preventDefault()
  }

  async function drop(event: DragEvent, folder: string) {
    event.preventDefault()
    event.stopPropagation()
    const row = dragged
    const fit = fits(folder)
    dragged = over = null
    if (!row || !fit) return
    try {
      if (row.kind === 'page') await app.movePage(row.page, folder)
      else await app.moveFolder(row.path, inside(folder, nameOf(row.path)))
    } catch (e) {
      app.fail(e)
    }
  }

  function follow(event: MouseEvent) {
    app.follow(event)
    onpick()
  }

  function find(element: Element): boolean {
    const key = element.closest<HTMLElement>('[data-row]')?.dataset.row
    clicked = list.find((row) => id(row) === key) ?? null
    return app.canManage && clicked !== null
  }

  /** Rows move only when a person opens a folder, not when the list is loaded. */
  let unfolding = false
  const isUnfolding = () => unfolding
  async function toggle(folder: string, open?: boolean) {
    unfolding = true
    app.toggle(folder, open)
    await tick()
    unfolding = false
  }

  function onkeydown(event: KeyboardEvent, row: Row & { kind: 'folder' }) {
    if (event.key === 'ArrowRight') void toggle(row.path, true)
    else if (event.key === 'ArrowLeft') void toggle(row.path, false)
  }
</script>

{#snippet pageRow(page: PageTitle, depth: number)}
  <a
    href={app.pageUrl(page.id)}
    title={page.title}
    onclick={follow}
    aria-current={current === page.id ? 'page' : undefined}
    style={indent(depth)}
    class="flex h-7 min-w-0 flex-1 items-center gap-1.5 rounded-md pr-1 -outline-offset-2! pointer-coarse:h-10"
  >
    <span class="ml-4.5 flex text-faded"><Icon name="page" /></span><span class="truncate">{page.title}</span>
  </a>
  {#if app.canManage}
    <Menu label={t('pageActions', { title: page.title })} class={actions}>
      {#snippet trigger()}<Icon name="more" />{/snippet}
      <PageItems {page} />
    </Menu>
  {/if}
{/snippet}

<ContextMenu onopen={find} class="min-h-full">
  {#snippet area()}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul class="min-h-full pb-8" ondragover={(e) => dragover(e, '')} ondrop={(e) => drop(e, '')}>
      {#each list as row (id(row))}
        <li
          data-row={id(row)}
          transition:unfold={{ on: isUnfolding }}
          draggable={app.canManage}
          ondragstart={(e) => {
            dragged = row
            e.dataTransfer!.effectAllowed = 'move'
            e.dataTransfer!.setData('text/plain', row.kind === 'page' ? `[[${row.page.title}]]` : row.name)
          }}
          ondragend={() => (dragged = over = null)}
          ondragover={(e) => dragover(e, target(row))}
          ondrop={(e) => drop(e, target(row))}
          class={[
            'group mb-px flex items-center rounded-md [content-visibility:auto] [contain-intrinsic-size:auto_1.75rem] pointer-coarse:[contain-intrinsic-size:auto_2.5rem]',
            row.kind === 'page' && current === row.page.id ? 'bg-ink/9' : 'hover:bg-ink/5',
            over && over === target(row) && 'bg-marker/60',
          ]}
        >
          {#if row.kind === 'page'}
            {@render pageRow(row.page, row.depth)}
          {:else}
            <button
              type="button"
              title={row.name}
              aria-expanded={row.open}
              onclick={() => toggle(row.path)}
              onkeydown={(e) => onkeydown(e, row)}
              style={indent(row.depth)}
              class="flex h-7 min-w-0 flex-1 items-center gap-1.5 rounded-md pr-1 text-left -outline-offset-2! pointer-coarse:h-10"
            >
              <span class={['-mr-0.5 flex text-faded transition-transform duration-200 motion-reduce:transition-none *:size-3.5!', row.open && 'rotate-90']}><Icon name="right" /></span>
              <span class="flex text-faded"><Icon name={row.open ? 'folderOpen' : 'folder'} /></span><span class="truncate">{row.name}</span>
            </button>
            {#if app.canManage}
              <Menu label={t('pageActions', { title: row.name })} class={actions}>
                {#snippet trigger()}<Icon name="more" />{/snippet}
                <FolderItems folder={row.path} {oncreate} />
              </Menu>
              <IconButton icon="plus" label={t('newPage')} class={actions} onclick={() => oncreate(row.path)} />
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  {/snippet}
  {#if clicked?.kind === 'page'}<PageItems page={clicked.page} />
  {:else if clicked}<FolderItems folder={clicked.path} {oncreate} />{/if}
</ContextMenu>
