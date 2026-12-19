<!-- Asks for one name: of a new project, or instead of an old one. -->
<script lang="ts">
  import { Button, Dialog, Input } from '@recall/ui'
  import { app } from '../lib/app.svelte'
  import { t } from '../lib/i18n.svelte'

  interface Props {
    open: boolean
    title: string
    description?: string
    label: string
    /** What the field starts with. */
    value?: string
    action: string
    maxlength: number
    /** Nothing is an answer too. */
    optional?: boolean
    /** The dialog stays open if this fails. */
    onsave: (name: string) => Promise<unknown>
  }
  let { open = $bindable(), title, description, label, value = '', action, maxlength, optional = false, onsave }: Props = $props()
  let name = $state('')
  let busy = $state(false)

  $effect.pre(() => {
    if (open) name = value
  })

  async function save(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    try {
      await onsave(name)
      open = false
    } catch (e) {
      app.fail(e)
    }
    busy = false
  }
</script>

<Dialog bind:open {title} {description} closeLabel={t('close')}>
  <form class="flex flex-wrap gap-2" onsubmit={save}>
    <Input class="flex-1 basis-56" {label} bind:value={name} {maxlength} required={!optional} />
    <Button variant="main" type="submit" disabled={busy || !(optional || name.trim())}>{action}</Button>
  </form>
</Dialog>
