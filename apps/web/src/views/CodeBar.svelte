<!-- The language of a code block and a button that copies it. -->
<script lang="ts">
  import { Button, Icon, Select } from '@recall/ui'
  import { languageOf, languages, written } from '../editor/languages'
  import { t } from '../lib/i18n.svelte'

  interface Props {
    params: string
    editable: boolean
    onchange: (language: string) => void
    oncopy: () => void
  }
  let { params, editable, onchange, oncopy }: Props = $props()
  // svelte-ignore state_referenced_locally
  let shown = $state(params)
  /** The block was changed. */
  export const show = (next: string) => void (shown = next)

  /** A language without colors, such as `mermaid`, stays what it is. */
  const value = $derived(languageOf(shown) ?? written(shown))
  const items = $derived([
    { value: '', label: t('plainText') },
    ...(value && !languages[value] ? [{ value, label: value }] : []),
    ...Object.entries(languages).map(([value, label]) => ({ value, label })),
  ])
</script>

{#if editable}
  <Select plain {value} {items} label={t('codeLanguage')} {onchange} />
{:else if value}
  <span class="px-2 text-sm text-faded">{languages[value] ?? value}</span>
{/if}
<Button class="px-2 text-faded" title={t('copyText')} aria-label={t('copyText')} onclick={oncopy}><Icon name="copy" /></Button>
