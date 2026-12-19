<script lang="ts">
  import { Badge, Button, Icon, IconButton, SettingGroup } from '@recall/ui'
  import { account, type DeletedProject } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { date, t } from '../../lib/i18n.svelte'
  import NameDialog from '../NameDialog.svelte'

  let deleted = $state<DeletedProject[]>([])
  let creating = $state(false)

  const load = async () => (deleted = await account.deletedProjects())
  load().catch((e) => app.fail(e))

  async function create(name: string) {
    const project = await account.createProject(name)
    await app.refreshProjects()
    app.openProject(project.id)
  }

  async function restore(id: string) {
    try {
      await account.restoreProject(id)
      await Promise.all([app.refreshProjects(), load()])
    } catch (e) {
      app.fail(e)
    }
  }
</script>

<div class="flex flex-wrap items-center justify-between gap-3 pb-4">
  <p class="text-faded">{t('projectsHint')}</p>
  <div class="flex flex-wrap gap-2">
    <Button variant="soft" onclick={() => app.importProject()}><Icon name="upload" />{t('importProject')}</Button>
    <Button variant="main" onclick={() => (creating = true)}><Icon name="plus" />{t('newProject')}</Button>
  </div>
</div>
<SettingGroup>
<ul>
  {#each app.projects as project (project.id)}
    <li class="flex items-center gap-2 border-t border-ink/7 py-1.5 first:border-0">
      <div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-1">
        <a class="truncate hover:underline" href="/w/{project.id}" onclick={(e) => app.follow(e)}>{project.name}</a>
        {#if project.id === app.project?.id}<Badge tone="marker">{t('opened')}</Badge>{/if}
        {#if project.default}<Badge>{t('mainProject')}</Badge>{/if}
        {#if project.members}<Badge icon="lock">{t('peopleCount', { n: project.members.length })}</Badge>{/if}
      </div>
      <IconButton icon="settings" class="-mr-1.5 text-faded" label="{t('projectSettings')}: {project.name}" onclick={() => app.openSettings(`project/${project.id}`)} />
    </li>
  {/each}
</ul>
</SettingGroup>

{#if deleted.length}
  <SettingGroup label={t('deletedProjects')}>
  <ul>
    {#each deleted as project (project.id)}
      <li class="flex items-center gap-2 border-t border-ink/7 py-1.5 first:border-0">
        <div class="min-w-0 flex-1">
          <div class="truncate">{project.name}</div>
          <div class="text-sm text-faded">{t('deletedUntil', { date: date(project.until_ms) })}</div>
        </div>
        <Button variant="soft" onclick={() => restore(project.id)}><Icon name="restore" />{t('restore')}</Button>
      </li>
    {/each}
  </ul>
  </SettingGroup>
{/if}

<NameDialog
  bind:open={creating}
  title={t('newProject')}
  description={t('projectHint')}
  label={t('projectName')}
  action={t('create')}
  maxlength={60}
  onsave={create}
/>
