<!-- Everything that can be set up, for the person, the project and the server, and who made this. -->
<script lang="ts">
  import { PanelDialog, type PanelGroup } from '@recall/ui'
  import type { Component } from 'svelte'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'
  import About from './settings/About.svelte'
  import Appearance from './settings/Appearance.svelte'
  import Connect from './settings/Connect.svelte'
  import EditorSettings from './settings/EditorSettings.svelte'
  import General from './settings/General.svelte'
  import Legal from './settings/Legal.svelte'
  import People from './settings/People.svelte'
  import Project from './settings/Project.svelte'
  import Projects from './settings/Projects.svelte'
  import Shortcuts from './settings/Shortcuts.svelte'

  const views: Record<string, Component> = {
    general: General,
    appearance: Appearance,
    editor: EditorSettings,
    shortcuts: Shortcuts,
    connect: Connect,
    projects: Projects,
    people: People,
    about: About,
    legal: Legal,
  }

  // The last section stays in the window while it closes.
  let last = ''
  const panel = $derived((last = app.panel ?? last))

  // `project` is the open one, `project/{id}` is any other.
  const wanted = $derived(panel.startsWith('project/') ? panel.slice(8) : app.project?.id)
  const project = $derived(app.projects.find((one) => one.id === wanted) ?? app.project)
  const section = $derived(panel.split('/')[0]!)

  const groups = $derived.by((): PanelGroup[] => {
    const all: (PanelGroup | false)[] = [
      // Before sign-in there is nobody to set things up for.
      (app.me !== null || app.guest) && {
        label: t('personal'),
        items: [
          { id: 'general', label: t('general'), icon: 'sliders' },
          { id: 'appearance', label: t('appearance'), icon: 'palette' },
          ...(app.guest && !app.editable ? [] : [{ id: 'editor', label: t('editor'), icon: 'type' } as const]),
          { id: 'shortcuts', label: t('shortcuts'), icon: 'keyboard' },
          ...(app.me ? [{ id: 'connect', label: t('connect'), icon: 'ai' } as const] : []),
        ],
      },
      app.isAdmin && {
        label: t('server'),
        items: [
          ...(project ? [{ id: 'project', label: project.name, icon: 'project' } as const] : []),
          { id: 'projects', label: t('projects'), icon: 'folders' },
          ...(app.me?.accounts ? [{ id: 'people', label: t('people'), icon: 'people' } as const] : []),
        ],
      },
      {
        label: 'Recall',
        items: [
          { id: 'about', label: t('about'), icon: 'info' },
          { id: 'legal', label: t('legal'), icon: 'legal' },
        ],
      },
    ]
    return all.filter((group) => group !== false)
  })
  const known = $derived(groups.some((group) => group.items.some((item) => item.id === section)))
  const shown = $derived(known ? section : groups[0]!.items[0]!.id)
  const View = $derived(views[shown])
</script>

<PanelDialog
  bind:open={() => app.panel !== null, (open) => !open && app.closeSettings()}
  title={t('settings')}
  {groups}
  current={shown}
  listing={!known}
  onselect={(id) => app.openSettings(id)}
  onback={() => app.openSettings()}
  closeLabel={t('close')}
  backLabel={t('back')}
>
  {#if shown === 'project' && project}
    {#key project.id}<Project {project} />{/key}
  {:else if View}
    <View />
  {/if}
</PanelDialog>
