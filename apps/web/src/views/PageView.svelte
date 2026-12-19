<script lang="ts">
  import { Button, Dialog, Icon, Menu } from '@recall/ui'
  import { onDestroy, onMount, tick, untrack } from 'svelte'
  import { Editor } from '../editor/editor'
  import { ApiError, type PageInfo } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { tags } from '../wasm/recall_wasm'
  import { Session, type Status } from '../lib/session'
  import { t } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'
  import EditorMenus from './EditorMenus.svelte'
  import NotFound from './NotFound.svelte'
  import PageItems from './PageItems.svelte'
  import PageMenu from './PageMenu.svelte'
  import ShareLinks from './ShareLinks.svelte'

  /** How often to look for changes made elsewhere. */
  const POLL = 10_000

  let { id }: { id: string } = $props()
  let info = $state<PageInfo | null>(null)
  let missing = $state(false)
  let title = $state('')
  let status = $state<Status>('saved')
  let sharing = $state(false)
  let editor = $state.raw<Editor | null>(null)
  /** Grows with every change in the editor, so that menus follow it. */
  let version = $state(0)
  let block = $state<{ top: number; number: number } | null>(null)
  let place = $state<HTMLElement>()
  let menus = $state<EditorMenus>()
  let session: Session | null = null
  let gone = false

  onMount(() => {
    void load()
    const timer = setInterval(() => document.visibilityState === 'visible' && void poll(), POLL)
    return () => clearInterval(timer)
  })

  onDestroy(() => {
    gone = true
    if (app.shown?.id === id) app.shown = null
    void session?.close()
    editor?.destroy()
    document.title = 'Recall'
  })

  async function load() {
    try {
      const first = await app.content.page(id)
      const opened = await Session.open(app.content, id, first.version)
      if (gone) return
      session = opened
      info = first
      title = first.title
      document.title = first.title
      app.visit(id)
      const made = new Editor(place!, opened.text, {
        editable: first.edit,
        placeholder: t('write'),
        fileUrl: app.content.fileUrl,
        onChange: () => opened.change(),
        onUpdate: () => ((version += 1), (block = null)),
        onSuggestKey: (event) => menus?.onkey(event) ?? false,
        openPage,
        openTag: (tag) => app.canSearch && app.openTag(tag),
        copy: (text) => void app.copy(text),
        uploadImage: upload,
      })
      opened.attach({
        read: () => made.text,
        ready: () => !gone && !made.view.composing,
        show: (text) => made.replace(text),
        onStatus: (next) => {
          status = next
          if (next === 'saved') app.setTags(id, tags(made.text))
        },
      })
      editor = made
      app.editable = first.edit
      app.shown = { id, text: () => made.text, save: () => opened.save() }
      await tick()
      if (first.title.startsWith(t('untitled')) && !opened.text) document.getElementById('title')?.focus()
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) missing = true
      else app.fail(e)
    }
  }

  // Renamed from the list of pages.
  const entry = $derived(app.pages.find((page) => page.id === id))
  const listed = $derived(entry?.title)
  $effect(() => {
    if (listed && info && listed !== untrack(() => info!.title)) void poll()
  })

  async function poll() {
    if (!session || !info || gone) return
    try {
      const next = await app.content.page(id)
      if (next.title !== info.title) {
        if (title === info.title) title = next.title
        document.title = next.title
        void app.refresh()
      }
      info = next
      await session.refresh(next.version)
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) missing = true
    }
  }

  async function rename() {
    const next = title.trim()
    if (!info || next === info.title) return
    if (!next) {
      title = info.title
      return
    }
    try {
      await app.content.rename(id, next)
      info.title = next
      document.title = next
      await app.refresh()
      await poll()
    } catch (e) {
      title = info.title
      app.fail(e)
    }
  }

  async function openPage(target: string) {
    const name = target.split(/[|#]/)[0]!.trim()
    const page = app.find(name) ?? (app.canManage ? await app.create(name) : null)
    if (page) app.openPage(page.id)
    else app.say(t(app.guest ? 'notShared' : 'notFoundTitle'))
  }

  async function upload(file: File) {
    app.say(t('uploading'))
    try {
      const src = await app.content.upload(file)
      app.notice = null
      return src
    } catch (e) {
      app.fail(e)
      return null
    }
  }

  function point(event: PointerEvent) {
    if (event.pointerType !== 'mouse' || !editor || app.guest || !settings.value.blockNumbers) return
    if ((event.target as Element).closest('[data-ref]')) return
    block = editor.blockAt(event.clientY)
  }

  /** The address of the block for `recall read`. */
  const ref = $derived(block && info && `${info.title}#${block.number}`)
  const groups = $derived(
    [
      { name: t('linksFrom'), links: info?.links.filter((l) => !l.outgoing && l.id) ?? [] },
      { name: t('linksTo'), links: info?.links.filter((l) => l.outgoing) ?? [] },
    ].filter((group) => group.links.length),
  )

  const keepUnsaved = (event: BeforeUnloadEvent) => {
    if (session?.unsaved) event.preventDefault()
  }
  const autosize = 'field-sizing-content'
</script>

<svelte:window onfocus={poll} onbeforeunload={keepUnsaved} onresize={() => (version += 1)} />
<svelte:document onvisibilitychange={() => document.visibilityState === 'hidden' && session?.save()} />

{#if missing}
  <NotFound />
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div onpointermove={point} onpointerleave={() => (block = null)} class="min-h-full">
    <header class="sticky top-0 z-[4] flex h-11 items-center gap-1 bg-paper pr-2.5 text-sm text-faded transition-[padding] duration-250 ease-soft motion-reduce:transition-none max-md:pl-13 {settings.value.sidebar ? 'md:pl-4' : 'md:pl-12'}">
      <div class="min-w-0 flex-1 truncate">
        {#if entry?.folder}{entry.folder.replaceAll('/', ' / ')}{/if}
      </div>
      {#if info}
        <span class="mr-1 flex-none {status === 'failed' ? 'text-alarm' : ''}" aria-live="polite">
          {info.edit ? t(status === 'failed' ? 'notSaved' : status) : t('readOnly')}
        </span>
        {#if info.manage}
          <Button class="px-2 text-ink" onclick={() => (sharing = true)}><Icon name="share" /><span class="max-sm:sr-only">{t('share')}</span></Button>
        {/if}
        {#if entry}
          <Menu label={t('pageMenu')} class="control-square justify-center px-0!">
            {#snippet trigger()}<Icon name="more" />{/snippet}
            <PageItems page={entry} />
          </Menu>
        {/if}
      {/if}
    </header>

    <main class={['mx-auto max-w-(--text-width) px-6 pb-32 pt-4 sm:px-12', info && 'fade-in']} spellcheck={settings.value.spellcheck}>
      {#if info?.manage}
        <textarea
          id="title"
          rows="1"
          aria-label={t('untitled')}
          bind:value={title}
          onblur={rename}
          onfocus={(e) => title.startsWith(t('untitled')) && e.currentTarget.select()}
          onkeydown={(e) => {
            if (e.key !== 'Enter' || e.isComposing) return
            e.preventDefault()
            editor?.view.focus()
          }}
          class="font-(family-name:--text-font) {autosize} block w-full resize-none bg-transparent text-3xl font-semibold tracking-tight outline-none sm:text-4xl"
        ></textarea>
      {:else}
        <h1 class="font-(family-name:--text-font) text-3xl font-semibold tracking-tight sm:text-4xl">{title}</h1>
      {/if}

      <PageMenu {editor} edit={info?.edit ?? false} {openPage} {upload}>
        <div bind:this={place} class={[!app.canSearch && 'tags-off']} onscrollcapture={() => (version += 1)}></div>
      </PageMenu>

      {#if groups.length}
        <section data-links class="mt-16 border-t border-line pt-6" aria-label={t('links')}>
          {#each groups as group (group.name)}
            <h2 class="mb-1 mt-4 text-sm text-faded first:mt-0">{group.name}</h2>
            <ul>
              {#each group.links as link (link.relation + link.title)}
                <li class="py-0.5">
                  {#if link.relation}<span class="text-faded">{link.relation}: </span>{/if}
                  <button class="text-left font-medium text-link hover:underline" onclick={() => (link.id ? app.openPage(link.id) : openPage(link.title))}>{link.title}</button>
                </li>
              {/each}
            </ul>
          {/each}
        </section>
      {/if}
    </main>

    {#if block && ref && place}
      <button
        data-ref
        class="fixed z-[3] hidden h-7 w-11 rounded text-right text-sm text-faded hover:bg-ink/8 hover:text-ink sm:block"
        style="top:{block.top}px;left:{place.getBoundingClientRect().left - 48}px;padding-right:8px"
        title={t('copyRef', { ref: ref! })}
        aria-label={t('copyRef', { ref: ref! })}
        onclick={() => app.copy(ref!)}>#{block.number}</button
      >
    {/if}
  </div>
  {#if editor && info?.edit}<EditorMenus bind:this={menus} {editor} {version} />{/if}
{/if}

<Dialog bind:open={sharing} title={t('shareTitle')} description={t('shareHint')} closeLabel={t('close')}>
  <ShareLinks project={app.project!.id} page={id} />
</Dialog>
