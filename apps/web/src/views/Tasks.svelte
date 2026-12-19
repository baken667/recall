<!-- Dialogs about pages and folders. One place, so that any menu can ask for them. -->
<script lang="ts">
  import { ConfirmDialog } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import { inside, nameOf, parentOf } from '../lib/folders'
  import { t } from '../lib/i18n.svelte'
  import MoveDialog from './MoveDialog.svelte'
  import NameDialog from './NameDialog.svelte'

  const task = $derived(app.task)
  const isOpen = (kind: string) => app.asking && task?.kind === kind
  const close = (open: boolean) => {
    if (!open) app.asking = false
  }

  async function removePage(id: string) {
    try {
      await app.content.remove(id)
      if (app.view.name === 'page' && app.view.id === id) app.home()
      await app.refresh()
    } catch (e) {
      app.fail(e)
    }
  }

  async function removeFolder(path: string) {
    try {
      await app.content.removeFolder(path)
      await app.refresh()
    } catch (e) {
      app.fail(e)
    }
  }
</script>

{#if task && 'page' in task}
  {const page = $derived(task.page)}
  <NameDialog
    bind:open={() => isOpen('renamePage'), close}
    title={t('renamePage')}
    label={t('pageName')}
    value={page.title}
    action={t('rename')}
    maxlength={200}
    onsave={async (title) => {
      await app.content.rename(page.id, title)
      await app.refresh()
    }}
  />
  <MoveDialog bind:open={() => isOpen('movePage'), close} name={page.title} from={page.folder} onpick={(to) => app.movePage(page, to)} />
  <ConfirmDialog
    bind:open={() => isOpen('deletePage'), close}
    title={t('deleteAsk', { title: page.title })}
    action={t('delete')}
    cancel={t('cancel')}
    onconfirm={() => removePage(page.id)}
  />
{:else if task}
  {const folder = $derived((task as { folder: string }).folder)}
  <NameDialog
    bind:open={() => isOpen('newFolder'), close}
    title={t('newFolder')}
    description={folder || undefined}
    label={t('folderName')}
    action={t('create')}
    maxlength={100}
    onsave={(name) => app.createFolder(folder, name.trim())}
  />
  <NameDialog
    bind:open={() => isOpen('renameFolder'), close}
    title={t('renameFolder')}
    label={t('folderName')}
    value={nameOf(folder)}
    action={t('rename')}
    maxlength={100}
    onsave={(name) => app.moveFolder(folder, inside(parentOf(folder), name.trim()))}
  />
  <MoveDialog
    bind:open={() => isOpen('moveFolder'), close}
    name={nameOf(folder)}
    from={parentOf(folder)}
    without={folder}
    onpick={(to) => app.moveFolder(folder, inside(to, nameOf(folder)))}
  />
  <ConfirmDialog
    bind:open={() => isOpen('deleteFolder'), close}
    title={t('deleteFolderAsk', { name: nameOf(folder) })}
    action={t('deleteFolder')}
    cancel={t('cancel')}
    onconfirm={() => removeFolder(folder)}
  />
{/if}
