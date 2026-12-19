<script lang="ts">
  import { Segmented, Select, Setting, SettingGroup, Switch } from '@recall/ui'
  import { app } from '../../lib/app.svelte'
  import { t } from '../../lib/i18n.svelte'
  import { settings } from '../../lib/settings.svelte'

  const sample = $derived(t('sample').split(/(?<=, )/))
</script>

<div class="mb-5 rounded-xl border border-ink/8 px-5 py-4" aria-hidden="true">
  <div class="prose min-h-0!"><p>{sample.slice(0, -1).join('')}<span class="text-link underline underline-offset-4">{sample.at(-1)}</span></p></div>
</div>
<SettingGroup>
<Setting title={t('font')}>
  <Segmented
    label={t('font')}
    items={[
      { value: 'sans', label: t('fontSans') },
      { value: 'serif', label: t('fontSerif') },
      { value: 'mono', label: t('fontMono') },
    ]}
    value={settings.value.font}
    onchange={(font) => settings.set({ font })}
  />
</Setting>
<Setting title={t('textSize')}>
  <Select plain
    label={t('textSize')}
    items={[
      { value: 'small', label: t('small') },
      { value: 'normal', label: t('normal') },
      { value: 'large', label: t('large') },
      { value: 'huge', label: t('huge') },
    ]}
    value={settings.value.textSize}
    onchange={(textSize) => settings.set({ textSize })}
  />
</Setting>
<Setting title={t('width')}>
  <Select plain
    label={t('width')}
    items={[
      { value: 'narrow', label: t('narrow') },
      { value: 'normal', label: t('widthNormal') },
      { value: 'wide', label: t('wide') },
      { value: 'full', label: t('full') },
    ]}
    value={settings.value.width}
    onchange={(width) => settings.set({ width })}
  />
</Setting>
</SettingGroup>
<SettingGroup>
<Setting title={t('spellcheck')} hint={t('spellcheckHint')}>
  <Switch label={t('spellcheck')} checked={settings.value.spellcheck} onchange={(spellcheck) => settings.set({ spellcheck })} />
</Setting>
{#if !app.guest}
  <Setting title={t('blockNumbers')} hint={t('blockNumbersHint')}>
    <Switch label={t('blockNumbers')} checked={settings.value.blockNumbers} onchange={(blockNumbers) => settings.set({ blockNumbers })} />
  </Setting>
{/if}
</SettingGroup>
