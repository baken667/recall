<script lang="ts">
  import { MenuItem, MenuSeparator } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'

  let { folder, oncreate }: { folder: string; oncreate: (folder: string) => void } = $props()
</script>

<MenuItem icon="pagePlus" onselect={() => oncreate(folder)}>{t('newPage')}</MenuItem>
<MenuItem icon="folderPlus" onselect={() => app.ask({ kind: 'newFolder', folder })}>{t('newFolder')}</MenuItem>
<MenuItem icon="upload" onselect={() => app.importMarkdown(folder)}>{t('importMarkdown')}</MenuItem>
<MenuSeparator />
<MenuItem icon="pencil" onselect={() => app.ask({ kind: 'renameFolder', folder })}>{t('renameFolder')}</MenuItem>
<MenuItem icon="folderMove" onselect={() => app.ask({ kind: 'moveFolder', folder })}>{t('moveTo')}</MenuItem>
<MenuSeparator />
<MenuItem icon="trash" danger onselect={() => app.ask({ kind: 'deleteFolder', folder })}>{t('deleteFolder')}</MenuItem>
