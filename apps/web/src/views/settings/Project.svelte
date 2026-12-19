<!-- One project: its name, who can open it, and the end of it. -->
<script lang="ts">
  import { Button, ConfirmDialog, Icon, Input, Setting, SettingGroup } from '@recall/ui'
  import { account, type Project } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { t } from '../../lib/i18n.svelte'
  import ShareLinks from '../ShareLinks.svelte'
  import Members from './Members.svelte'

  let { project }: { project: Project } = $props()
  // svelte-ignore state_referenced_locally
  let name = $state(project.name)
  let deleting = $state(false)

  async function rename(event: SubmitEvent) {
    event.preventDefault()
    try {
      await account.renameProject(project.id, name.trim())
      await app.refreshProjects()
      app.say(t('saved'))
    } catch (e) {
      app.fail(e)
    }
  }

  async function remove() {
    try {
      await account.deleteProject(project.id)
      app.openSettings('projects')
      await app.refreshProjects()
    } catch (e) {
      app.fail(e)
    }
  }
</script>

<SettingGroup>
<Setting title={t('projectName')}>
  <form class="flex gap-2" onsubmit={rename}>
    <Input label={t('projectName')} bind:value={name} maxlength={60} required class="w-46" />
    <Button variant="main" type="submit" disabled={!name.trim() || name.trim() === project.name}>{t('save')}</Button>
  </form>
</Setting>
<Setting title={t('projectId')} hint={t('projectIdHint')}><code class="font-mono text-sm">{project.id}</code></Setting>
</SettingGroup>
<SettingGroup>
{#if app.me?.accounts}
  <Setting title={t('whoCanOpen')} wide><Members {project} /></Setting>
{/if}
<Setting title={t('shareAll')} hint={t('shareAllHint')} wide><ShareLinks project={project.id} page={null} /></Setting>
</SettingGroup>
<SettingGroup>
<Setting title={t('exportProject')} hint={t('exportProjectHint')} wide>
  <div class="flex flex-wrap gap-2">
    <Button variant="soft" onclick={() => app.exportProject(project.id, 'recall')}><Icon name="download" />{t('archiveRecall')}</Button>
    <Button variant="soft" onclick={() => app.exportProject(project.id, 'markdown')}><Icon name="download" />{t('archiveMarkdown')}</Button>
  </div>
</Setting>
</SettingGroup>
<SettingGroup>
<Setting title={t('deleteProject')} hint={t(project.default ? 'default_project' : 'deleteProjectHint')}>
  {#if !project.default}<Button variant="danger" onclick={() => (deleting = true)}>{t('deleteProject')}</Button>{/if}
</Setting>
</SettingGroup>

<ConfirmDialog
  bind:open={deleting}
  title={t('deleteProjectAsk', { name: project.name })}
  action={t('deleteProject')}
  cancel={t('cancel')}
  onconfirm={remove}
/>
