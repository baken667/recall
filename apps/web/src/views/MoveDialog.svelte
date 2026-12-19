<!-- Finds a folder by a part of its name, or makes a new one. -->
<script lang="ts">
  import { CommandDialog, CommandItem, Icon } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'

  interface Props {
    open: boolean
    /** What is moved. */
    name: string
    /** Where it is now: not offered. */
    from: string
    /** A folder cannot be put into itself. */
    without?: string
    onpick: (folder: string) => Promise<void>
  }
  let { open = $bindable(), name, from, without, onpick }: Props = $props()
  let query = $state('')
  const wanted = $derived(query.trim().toLowerCase())
  const folders = $derived(
    ['', ...app.folders].filter(
      (path) =>
        path !== from &&
        !(without && (path === without || path.startsWith(`${without}/`))) &&
        (path || t('topLevel')).toLowerCase().includes(wanted),
    ),
  )
  const isNew = $derived(wanted !== '' && !app.folders.some((path) => path.toLowerCase() === wanted))

  $effect.pre(() => {
    if (open) query = ''
  })

  async function pick(folder: string) {
    open = false
    try {
      await onpick(folder)
      app.say(t('moved'))
    } catch (e) {
      app.fail(e)
    }
  }
</script>

<CommandDialog bind:open bind:query label={t('moveTo')} placeholder={t('movePlaceholder', { name })}>
  {#each folders as path (path)}
    <CommandItem value="/{path}" onselect={() => pick(path)}>
      <span class="flex items-center gap-2.5"><span class="flex text-faded"><Icon name={path ? 'folder' : 'home'} /></span><span class="truncate">{path.replaceAll('/', ' / ') || t('topLevel')}</span></span>
    </CommandItem>
  {/each}
  {#if isNew}
    {const path = $derived(query.trim())}
    <CommandItem value="new" onselect={() => pick(path)}>
      <span class="flex items-center gap-2.5"><span class="flex text-faded"><Icon name="folderPlus" /></span><span class="truncate">{t('createFolder', { name: path })}</span></span>
    </CommandItem>
  {/if}
</CommandDialog>
