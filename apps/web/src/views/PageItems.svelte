<!-- What can be done with a page, for every menu that offers it. -->
<script lang="ts">
  import { MenuItem, MenuSeparator } from '@recall/ui'
  import { keysOf } from '../lib/actions'
  import type { PageTitle } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { t, type Key } from '../lib/i18n.svelte'

  let { page }: { page: PageTitle } = $props()
  /** Shortcuts are about the open page only. */
  const keys = (key: Key) => (app.current?.id === page.id && keysOf(key)) || undefined
</script>

{#if app.canManage}
  <MenuItem icon="pencil" keys={keys('renamePage')} onselect={() => app.ask({ kind: 'renamePage', page })}>{t('renamePage')}</MenuItem>
  <MenuItem icon="folderMove" keys={keys('movePage')} onselect={() => app.ask({ kind: 'movePage', page })}>{t('moveTo')}</MenuItem>
{/if}
{#if !app.guest}
  <MenuItem icon="graph" onselect={() => app.openGraph(page.id)}>{t('showInGraph')}</MenuItem>
  <MenuSeparator />
{/if}
<MenuItem icon="download" keys={keys('exportMarkdown')} onselect={() => app.exportMarkdown(page)}>{t('exportMarkdown')}</MenuItem>
<MenuItem icon="image" onselect={() => app.exportMarkdown(page, true)}>{t('exportZip')}</MenuItem>
<MenuItem icon="page" keys={keys('exportPdf')} onselect={() => app.exportPdf(page)}>{t('exportPdf')}</MenuItem>
{#if app.canManage}
  <MenuSeparator />
  <MenuItem icon="trash" danger keys={keys('deletePage')} onselect={() => app.ask({ kind: 'deletePage', page })}>{t('delete')}</MenuItem>
{/if}
