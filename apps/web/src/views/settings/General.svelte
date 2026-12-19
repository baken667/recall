<script lang="ts">
  import { Segmented, Select, Setting, SettingGroup } from '@recall/ui'
  import { app } from '../../lib/app.svelte'
  import { languages, t, type Language } from '../../lib/i18n.svelte'
  import { settings } from '../../lib/settings.svelte'

  const items = (Object.keys(languages) as Language[]).map((value) => ({ value, label: languages[value] }))
</script>

<SettingGroup note={t(!app.me ? 'settingsBrowser' : app.me.accounts ? 'settingsAccount' : 'settingsServer')}>
<Setting title={t('language')} hint={t('languageHint')}>
  <Select plain label={t('language')} {items} value={settings.value.language} onchange={(language) => settings.set({ language })} />
</Setting>
{#if !app.guest}
  <Setting title={t('start')}>
    <Segmented
      label={t('start')}
      items={[
        { value: 'home', label: t('startHome') },
        { value: 'last', label: t('startLast') },
      ]}
      value={settings.value.start}
      onchange={(start) => settings.set({ start })}
    />
  </Setting>
{/if}
{#if app.canManage}
  <Setting title={t('newPagesIn')} hint={t('newPagesHint')}>
    <Select plain
      label={t('newPagesIn')}
      items={[
        { value: 'top', label: t('newPagesTop') },
        { value: 'current', label: t('newPagesCurrent') },
      ]}
      value={settings.value.newPages}
      onchange={(newPages) => settings.set({ newPages })}
    />
  </Setting>
{/if}
</SettingGroup>
