<script lang="ts">
  import { Button, Icon, IconButton, Provider, Toaster, fade } from '@recall/ui'
  import { act, keysOf } from './lib/actions'
  import { app } from './lib/app.svelte'
  import { pressed } from './lib/keys'
  import { t, type Key } from './lib/i18n.svelte'
  import { settings } from './lib/settings.svelte'
  import Graph from './views/Graph.svelte'
  import Home from './views/Home.svelte'
  import Journal from './views/Journal.svelte'
  import NotFound from './views/NotFound.svelte'
  import PageView from './views/PageView.svelte'
  import Search from './views/Search.svelte'
  import Settings from './views/Settings.svelte'
  import Sidebar from './views/Sidebar.svelte'
  import SignIn from './views/SignIn.svelte'
  import Star from './views/Star.svelte'
  import Tags from './views/Tags.svelte'
  import Tasks from './views/Tasks.svelte'

  let menu = $state(false)
  const single = $derived(app.guest && app.pages.length <= 1)

  const problem = new URLSearchParams(location.search).get('problem')
  const problems = ['login_expired', 'login_failed', 'bad_invite', 'invite_needed', 'disabled']
  if (problem) history.replaceState(null, '', location.pathname)

  function onkeydown(event: KeyboardEvent) {
    if (event.repeat || event.isComposing || !(app.me || app.guest)) return
    const keys = pressed(event)
    if (keys && act(keys)) event.preventDefault()
  }

  async function create(folder?: string) {
    menu = false
    await app.newPage(folder)
  }
</script>

<svelte:window {onkeydown} />

<Provider>
{#if app.broken}
  <NotFound link />
{:else if !app.me && !app.guest}
  <SignIn problem={problem && problems.includes(problem) ? (problem as Key) : null} />
{:else}
  <div class="flex h-dvh overflow-hidden bg-shelf">
    {#if !single}
      <aside
        class="fixed inset-y-0 left-0 z-20 w-72 bg-shelf transition-[translate,margin,visibility] duration-250 ease-soft md:static md:w-62 md:flex-none md:translate-x-0 motion-reduce:transition-none
          {menu ? 'shadow-2xl' : 'invisible -translate-x-full'} {settings.value.sidebar ? 'md:visible' : 'md:invisible md:-ml-62'}"
      >
        <Sidebar oncreate={create} onsearch={() => ((menu = false), app.openSearch())} onpick={() => (menu = false)} />
      </aside>
      {#if menu}
        <button class="scrim z-10 md:hidden" out:fade={{ duration: 200 }} aria-label={t('close')} onclick={() => (menu = false)}></button>
      {/if}
    {/if}
    <!-- The page lies on the frame as a card. -->
    <div
      class={[
        'min-w-0 flex-1 overflow-y-auto bg-paper transition-[margin] duration-250 ease-soft motion-reduce:transition-none md:my-1.5 md:mr-1.5 md:rounded-[0.625rem] md:shadow-[0_0_0_1px_color-mix(in_srgb,var(--ink)_7%,transparent)]',
        (single || !settings.value.sidebar) && 'md:ml-1.5',
      ]}
      data-scroll
    >
      {#if !single}
        <div class="fixed left-2 top-0 z-[5] flex h-11 items-center md:hidden">
          <Button size="icon" class="bg-paper" onclick={() => (menu = true)} aria-label={t('menu')}><Icon name="menu" /></Button>
        </div>
        {#if !settings.value.sidebar}
          <div class="fade-in fixed left-4 top-1.5 z-[5] flex h-11 items-center max-md:hidden">
            <IconButton icon="sidebar" label={t('showSidebar')} keys={keysOf('toggleSidebar') || undefined} class="text-faded" onclick={() => settings.set({ sidebar: true })} />
          </div>
        {/if}
      {/if}
      {#if app.view.name === 'page'}
        {#key app.pageUrl(app.view.id)}
          <PageView id={app.view.id} />
        {/key}
      {:else if app.view.name === 'journal' && app.canManage}
        <Journal />
      {:else if app.view.name === 'graph'}
        {#key `${app.project?.id} ${app.view.around}`}<Graph around={app.view.around} />{/key}
      {:else if app.view.name === 'tags'}
        <Tags tag={app.view.tag} />
      {:else if app.view.name === 'home'}
        <Home oncreate={() => create()} onsearch={() => app.openSearch()} />
      {:else}
        <NotFound />
      {/if}
    </div>
  </div>
  <Search bind:open={app.searching} />
  <Tasks />
{/if}

<Settings />

{#if app.me && !app.guest}<Star />{/if}
<Toaster message={app.notice} />
</Provider>
