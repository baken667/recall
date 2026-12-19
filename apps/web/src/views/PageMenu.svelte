<!--
  The menu of what was clicked in the text: a picture or a link. Anywhere else the browser shows its
  own, with spelling and pasting.
-->
<script lang="ts">
  import { ContextMenu, MenuItem, MenuSeparator } from '@recall/ui'
  import type { Snippet } from 'svelte'
  import type { Editor, Target } from '../editor/editor'
  import { sizes, sizeOf } from '../editor/images'
  import { toHref } from '../editor/schema'
  import { app } from '../lib/app.svelte'
  import { chooseFiles, PICTURES } from '../lib/files'
  import { t } from '../lib/i18n.svelte'
  import NameDialog from './NameDialog.svelte'

  type Of<Kind> = Extract<Target, { kind: Kind }>
  interface Props {
    editor: Editor | null
    edit: boolean
    openPage: (target: string) => void
    upload: (file: File) => Promise<string | null>
    children: Snippet
  }
  let { editor, edit, openPage, upload, children }: Props = $props()
  let target = $state.raw<Target | null>(null)
  let asking = $state(false)
  const width = $derived(target?.kind === 'image' ? sizeOf(target.node).width : null)

  function find(element: Element): boolean {
    target = editor?.target(element) ?? null
    return target !== null
  }

  async function replace() {
    const place = target
    const [file] = await chooseFiles(PICTURES)
    const src = file && (await upload(file))
    if (src && place?.kind === 'image') editor?.setImage(place, { src })
  }
</script>

<ContextMenu onopen={find} class="mt-6">
  {#snippet area()}{@render children()}{/snippet}
  {#if target?.kind === 'image'}
    {const image = $derived(target as Of<'image'>)}
    {#if edit}
      {#each sizes as size (size.key)}
        <MenuItem icon="image" current={width === size.width} onselect={() => editor?.setImage(image, { width: size.width })}>{t(size.key)}</MenuItem>
      {/each}
      <MenuSeparator />
      <MenuItem icon="pencil" onselect={() => (asking = true)}>{t('caption')}</MenuItem>
      <MenuItem icon="imageReplace" onselect={replace}>{t('replaceImage')}</MenuItem>
    {/if}
    <MenuItem icon="download" onselect={() => app.savePicture(image.node.attrs.src, image.node.attrs.title || sizeOf(image.node).alt)}>{t('download')}</MenuItem>
    {#if edit}
      <MenuSeparator />
      <MenuItem icon="trash" danger onselect={() => editor?.remove(image)}>{t('deleteImage')}</MenuItem>
    {/if}
  {:else if target?.kind === 'link'}
    {const link = $derived(target as Of<'link'>)}
    <MenuItem icon="external" onselect={() => window.open(link.href, '_blank', 'noopener,noreferrer')}>{t('openLink')}</MenuItem>
    <MenuItem icon="copy" onselect={() => app.copy(link.href)}>{t('copy')}</MenuItem>
    {#if edit}
      <MenuSeparator />
      <MenuItem icon="pencil" onselect={() => (asking = true)}>{t('editLink')}</MenuItem>
      <MenuItem icon="close" onselect={() => editor?.setLink(link, null)}>{t('removeLink')}</MenuItem>
    {/if}
  {:else if target}
    {const page = $derived(target as Of<'page'>)}
    {const found = $derived(app.find(page.name))}
    <MenuItem icon="page" onselect={() => openPage(page.name)}>{t('openPage')}</MenuItem>
    {#if found}
      <MenuItem icon="copy" onselect={() => app.copy(location.origin + app.pageUrl(found.id))}>{t('copy')}</MenuItem>
    {/if}
    {#if edit}
      <MenuSeparator />
      <MenuItem icon="close" onselect={() => editor?.unlinkPage(page)}>{t('removeLink')}</MenuItem>
    {/if}
  {/if}
</ContextMenu>

{#if target?.kind === 'image'}
  {const image = $derived(target as Of<'image'>)}
  <NameDialog
    bind:open={asking}
    title={t('caption')}
    description={t('captionHint')}
    label={t('caption')}
    value={image.node.attrs.title ?? ''}
    action={t('save')}
    maxlength={300}
    optional
    onsave={async (title) => editor?.setImage(image, { title: title.trim() || null })}
  />
{:else if target?.kind === 'link'}
  {const link = $derived(target as Of<'link'>)}
  <NameDialog
    bind:open={asking}
    title={t('editLink')}
    label={t('linkPlaceholder')}
    value={link.href}
    action={t('save')}
    maxlength={2000}
    onsave={async (text) => {
      const href = toHref(text)
      if (href) editor?.setLink(link, href)
      else app.say(t('badLink'))
    }}
  />
{/if}
