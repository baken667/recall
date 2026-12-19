<script lang="ts">
  import { Icon, SuggestList, Toolbar, ToolbarToggle, type IconName } from '@recall/ui'
  import { toggleMark } from 'prosemirror-commands'
  import { TextSelection, type Command } from 'prosemirror-state'
  import {
    insertDivider,
    insertTable,
    toCode,
    toHeading,
    toList,
    toParagraph,
    toQuote,
  } from '../editor/commands'
  import type { Editor, Suggest } from '../editor/editor'
  import { schema, toHref } from '../editor/schema'
  import { app } from '../lib/app.svelte'
  import { chooseFiles, PICTURES } from '../lib/files'
  import { names, t, type Key } from '../lib/i18n.svelte'
  import { matching, tagsOf } from '../lib/tags'

  let { editor, version }: { editor: Editor; version: number } = $props()

  interface Item {
    label: string
    icon?: IconName
    /** How it looks in Markdown. */
    sign: string
    run: (suggest: Suggest) => void
  }

  let list = $state<ReturnType<typeof SuggestList>>()
  let linking = $state<string | null>(null)

  const command = (key: Key & IconName, sign: string, run: Command): Item & { names: string } => ({
    label: t(key),
    icon: key,
    names: names(key),
    sign,
    run: (suggest) => (editor.clear(suggest), editor.run(run)),
  })

  async function addPictures() {
    for (const file of await chooseFiles(PICTURES)) await editor.insertImage(file)
  }

  const blocks = $derived([
    command('text', '', toParagraph),
    command('heading1', '#', toHeading(1)),
    command('heading2', '##', toHeading(2)),
    command('heading3', '###', toHeading(3)),
    command('bullets', '-', toList('bullet_list')),
    command('numbers', '1.', toList('ordered_list')),
    command('tasks', '[ ]', toList('bullet_list', false)),
    command('quote', '>', toQuote),
    { ...command('code', '```', toCode), icon: 'codeBlock' as const },
    command('table', '', insertTable),
    command('divider', '---', insertDivider),
    { ...command('image', '', () => true), run: (s: Suggest) => (editor.clear(s), addPictures()) },
    {
      ...command('pageLink', '[[', () => true),
      run: (s: Suggest) => (editor.clear(s), editor.run((state, send) => (send?.(state.tr.insertText('[[')), true))),
    },
    {
      ...command('tag', '#', () => true),
      run: (s: Suggest) => (editor.clear(s), editor.run((state, send) => (send?.(state.tr.insertText('#')), true))),
    },
  ])

  const suggest = $derived((void version, editor.suggest()))
  const items = $derived.by((): Item[] => {
    if (!suggest) return []
    const query = suggest.query.toLowerCase()
    if (suggest.kind === 'slash') return blocks.filter((block) => block.names.split(' ').some((n) => n.startsWith(query)))
    if (suggest.kind === 'tag') {
      // What is being typed here may be saved already, and would suggest itself.
      const same = (tag: string) => tag.toLowerCase() === query
      const own = tagsOf(
        app.pages.map((page) => (page === app.current ? { ...page, tags: page.tags?.filter((tag) => !same(tag)) } : page)),
      )
      // A whole tag is typed, so Enter has to be a new line.
      if (own.some((tag) => same(tag.name))) return []
      return matching(own, query)
        .slice(0, 8)
        .map((tag) => ({ label: tag.name, icon: 'tag', sign: String(tag.pages), run: (s) => editor.insertTag(s, tag.name) }))
    }
    const found: Item[] = app.pages
      .filter((page) => page.title.toLowerCase().includes(query.trim()))
      .sort((a, b) => a.title.toLowerCase().indexOf(query) - b.title.toLowerCase().indexOf(query))
      .slice(0, 8)
      .map((page) => ({ label: page.title, icon: 'page', sign: '', run: (s) => editor.insertLink(s, page.title) }))
    const title = suggest.query.trim()
    if (title && app.canManage && !app.find(title))
      found.push({
        label: t('createPage', { title }),
        icon: 'plus',
        sign: '',
        run: async (s) => {
          editor.insertLink(s, title)
          await app.create(title)
        },
      })
    return found
  })

  export function onkey(event: KeyboardEvent): boolean {
    // The list is still there for a moment after it is closed.
    return menu !== null && (list?.onkey(event) ?? false)
  }

  const menu = $derived.by(() => {
    if (!suggest || !items.length) return null
    const at = editor.view.coordsAtPos(suggest.from)
    const below = innerHeight - at.bottom > 320 || at.top < 320
    const left = Math.max(8, Math.min(at.left, innerWidth - 272))
    return `left:${left}px;${below ? `top:${at.bottom + 6}px` : `bottom:${innerHeight - at.top + 6}px`}`
  })

  const toolbar = $derived.by(() => {
    void version
    const { state } = editor.view
    const { selection } = state
    if (!(selection instanceof TextSelection) || selection.empty || selection.$from.parent.type.spec.code) return null
    if (!editor.view.editable || !(editor.view.hasFocus() || linking !== null)) return null
    const from = editor.view.coordsAtPos(selection.from)
    const to = editor.view.coordsAtPos(selection.to)
    const top = from.top > 64 ? from.top - 46 : to.bottom + 8
    const has = (name: string) => state.doc.rangeHasMark(selection.from, selection.to, schema.marks[name]!)
    return { left: Math.max(8, Math.min(from.left, innerWidth - 264)), top, has }
  })

  const marks: [string, Key, IconName][] = [
    ['strong', 'bold', 'bold'],
    ['em', 'italic', 'italic'],
    ['strike', 'strike', 'strike'],
    ['code', 'inlineCode', 'code'],
  ]

  function toggleLink() {
    if (toolbar?.has('link')) editor.run(toggleMark(schema.marks.link!))
    else linking = ''
  }

  function setLink(event: SubmitEvent) {
    event.preventDefault()
    const href = toHref(linking!)
    if (href) editor.run(toggleMark(schema.marks.link!, { href, title: null }))
    linking = null
    editor.view.focus()
  }

  const focus = (input: HTMLInputElement) => input.focus()
</script>

{#if menu && suggest}
  <SuggestList
    bind:this={list}
    {items}
    label={t('menu')}
    style={menu}
    onpick={(item) => item.run(suggest)}
    ondismiss={() => editor.dismiss(suggest)}
  />
{:else if toolbar}
  <Toolbar label={t('text')} style="left:{toolbar.left}px;top:{toolbar.top}px">
    {#if linking !== null}
      <form onsubmit={setLink}>
        <input
          {@attach focus}
          bind:value={linking}
          onblur={() => (linking = null)}
          onkeydown={(e) => e.key === 'Escape' && editor.view.focus()}
          placeholder={t('linkPlaceholder')}
          aria-label={t('linkPlaceholder')}
          class="control w-60 bg-transparent px-2 outline-none"
        />
      </form>
    {:else}
      {#each marks as [mark, key, icon] (mark)}
        <ToolbarToggle label={t(key)} pressed={toolbar.has(mark)} onclick={() => editor.run(toggleMark(schema.marks[mark]!))}>
          <Icon name={icon} />
        </ToolbarToggle>
      {/each}
      <ToolbarToggle label={t('link')} pressed={toolbar.has('link')} onclick={toggleLink}><Icon name="link" /></ToolbarToggle>
    {/if}
  </Toolbar>
{/if}
