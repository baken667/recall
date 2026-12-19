<!-- Something to paste into a terminal or a file. -->
<script lang="ts">
  import { IconButton } from '@recall/ui'
  import { app } from '../../lib/app.svelte'
  import { t } from '../../lib/i18n.svelte'

  let { text }: { text: string } = $props()
</script>

<div class="flex items-start gap-1 rounded-lg bg-ink/5 py-1 pl-3 pr-1">
  <pre class="min-w-0 flex-1 overflow-x-auto py-1.5 font-mono text-sm">{text}</pre>
  <IconButton icon="copy" label={t('copyText')} onclick={() => app.copy(text)} />
</div>
