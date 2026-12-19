<script lang="ts">
  import { Setting, SettingGroup } from '@recall/ui'
  import { app } from '../../lib/app.svelte'
  import { t } from '../../lib/i18n.svelte'
  import Command from './Command.svelte'

  const project = $derived(app.project?.id ?? 'main')
  const config = $derived(
    JSON.stringify({ mcpServers: { recall: { command: 'recall', args: ['--project', project, 'mcp'] } } }, null, 2),
  )
</script>

<p class="mb-4 text-pretty text-faded">{t('connectHint')}</p>
<SettingGroup>
<Setting title="Claude Code" wide><Command text="claude mcp add --scope user recall -- recall --project {project} mcp" /></Setting>
<Setting title={t('connectOther')} hint={t('connectOtherHint')} wide><Command text={config} /></Setting>
<Setting title={t('connectImport')} hint={t('connectImportHint')} wide><Command text="recall --project {project} import ~/notes" /></Setting>
<Setting title={t('connectExport')} wide><Command text="recall --project {project} export ~/recall-pages" /></Setting>
</SettingGroup>
