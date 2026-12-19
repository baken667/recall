<script lang="ts">
  import { Avatar, Button, Icon, IconButton, Kbd, Menu, MenuItem, MenuSeparator } from '@recall/ui'
  import { keysOf } from '../lib/actions'
  import { account } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'
  import Logo from '../lib/Logo.svelte'
  import { settings } from '../lib/settings.svelte'
  import PageTree from './PageTree.svelte'

  interface Props {
    /** In a folder, or where the settings say. */
    oncreate: (folder?: string) => void
    onsearch: () => void
    onpick: () => void
  }
  let { oncreate, onsearch, onpick }: Props = $props()
  const item = 'w-full justify-start gap-2 px-2'

  function follow(event: MouseEvent) {
    app.follow(event)
    onpick()
  }

  function configure(section?: string) {
    onpick()
    app.openSettings(section)
  }

  async function signOut() {
    await settings.flush()
    await account.signOut().catch((e) => app.fail(e))
    location.href = '/'
  }
</script>

<div class="flex h-full flex-col">
  <div class="flex items-center gap-1 px-2 pb-1.5 pt-2.5">
    {#if app.guest || !app.project}
      <div class="flex h-7.5 flex-1 items-center gap-2 px-1.5 font-semibold"><Logo />Recall</div>
    {:else}
      <div class="min-w-0 flex-1">
        <Menu label="{t('project')}: {app.project.name}" class="max-w-full px-1.5! font-semibold">
          {#snippet trigger()}
            <Logo /><span class="truncate">{app.project?.name}</span><span class="flex text-faded"><Icon name="down" /></span>
          {/snippet}
          {#each app.projects as project (project.id)}
            <MenuItem current={project.id === app.project?.id} onselect={() => app.openProject(project.id)}>{project.name}</MenuItem>
          {/each}
          {#if app.canManage}
            <MenuSeparator />
            <MenuItem icon="upload" onselect={() => app.importMarkdown('')}>{t('importMarkdown')}</MenuItem>
          {/if}
          {#if app.isAdmin}
            <MenuSeparator />
            <MenuItem icon="settings" onselect={() => configure('project')}>{t('projectSettings')}</MenuItem>
            <MenuItem icon="folders" onselect={() => configure('projects')}>{t('manageProjects')}</MenuItem>
            <MenuItem icon="upload" onselect={() => app.importProject()}>{t('importProject')}</MenuItem>
          {/if}
        </Menu>
      </div>
    {/if}
    <IconButton icon="sidebar" label={t('hideSidebar')} keys={keysOf('toggleSidebar') || undefined} class="text-faded max-md:hidden" onclick={() => settings.set({ sidebar: false })} />
  </div>
  <div class="px-2">
    <Button class={item} onclick={onsearch}>
      <span class="flex text-faded"><Icon name="search" /></span>{t('search')}{#if keysOf('search')}<span class="ml-auto max-md:hidden"><Kbd keys={keysOf('search')} /></span>{/if}
    </Button>
    {#if app.canManage}
      <Button class={item} href="/journal" onclick={follow} aria-current={app.view.name === 'journal' ? 'page' : undefined}>
        <span class="flex text-faded"><Icon name="clock" /></span>{t('journal')}
      </Button>
    {/if}
    {#if app.project}
      <Button class={item} href="/w/{app.project.id}/graph" onclick={follow} aria-current={app.view.name === 'graph' ? 'page' : undefined}>
        <span class="flex text-faded"><Icon name="graph" /></span>{t('graph')}
      </Button>
      {@render tags()}
      {#if app.isAdmin}
        <Button class={item} onclick={() => configure('project')}>
          <span class="flex text-faded"><Icon name="project" /></span>{t('projectSettings')}
        </Button>
      {/if}
    {:else if app.pages.some((page) => page.tags?.length)}
      {@render tags()}
    {/if}
  </div>
  {#if app.guest || app.project}
    <div class="mt-3 flex h-8 items-center pl-4 pr-2 text-sm text-faded">
      <h2 class="flex-1">{t('pages')}</h2>
      {#if app.canManage}
        <IconButton icon="folderPlus" label={t('newFolder')} onclick={() => app.ask({ kind: 'newFolder', folder: '' })} />
        <IconButton icon="pagePlus" label={t('newPage')} onclick={() => oncreate()} />
      {/if}
    </div>
  {/if}
  <nav class="min-h-0 flex-1 overflow-y-auto px-2" aria-label={t('pages')}>
    <PageTree {oncreate} {onpick} />
  </nav>
  <div class="flex items-center gap-1 px-2 pb-2 pt-1.5">
    {#if app.me?.accounts}
      <div class="min-w-0 flex-1">
        <Menu label={app.me.name} class="max-w-full">
          {#snippet trigger()}<Avatar name={app.me!.name} /><span class="truncate" title={app.me!.email}>{app.me!.name}</span>{/snippet}
          <MenuItem icon="settings" keys={keysOf('settings') || undefined} onselect={() => configure()}>{t('settings')}</MenuItem>
          <MenuItem icon="info" onselect={() => configure('about')}>{t('about')}</MenuItem>
          <MenuSeparator />
          <MenuItem icon="signOut" onselect={signOut}>{t('signOut')}</MenuItem>
        </Menu>
      </div>
      <IconButton icon="settings" label={t('settings')} keys={keysOf('settings') || undefined} class="text-faded" onclick={() => configure()} />
    {:else}
      <Button class={item} onclick={() => configure()}><span class="flex text-faded"><Icon name="settings" /></span>{t('settings')}</Button>
    {/if}
  </div>
</div>

{#snippet tags()}
  <Button class={item} href={app.tagUrl()} onclick={follow} aria-current={app.view.name === 'tags' ? 'page' : undefined}>
    <span class="flex text-faded"><Icon name="tag" /></span>{t('tags')}
  </Button>
{/snippet}
