<script lang="ts">
  import { Segmented, Setting, SettingGroup, themes } from '@recall/ui'
  import { t } from '../../lib/i18n.svelte'
  import { settings } from '../../lib/settings.svelte'
</script>

<SettingGroup>
<Setting title={t('mode')} hint={t('modeHint')}>
  <Segmented
    label={t('mode')}
    items={[
      { value: 'system', label: t('modeSystem'), icon: 'monitor' },
      { value: 'light', label: t('themeLight'), icon: 'sun' },
      { value: 'dark', label: t('themeDark'), icon: 'moon' },
    ]}
    value={settings.value.mode}
    onchange={(mode) => settings.set({ mode })}
  />
</Setting>
<Setting title={t('theme')} wide>
  <div role="radiogroup" aria-label={t('theme')} class="grid grid-cols-2 gap-3 sm:grid-cols-3">
    {#each themes as theme (theme.id)}
      <label class="group cursor-pointer">
        <input
          type="radio"
          name="theme"
          class="peer sr-only"
          value={theme.id}
          checked={settings.value.theme === theme.id}
          onchange={() => settings.set({ theme: theme.id })}
        />
        <!-- The colors of the theme itself. -->
        <span
          data-theme={theme.id}
          class={['flex h-20 overflow-hidden rounded-lg border border-line bg-paper outline-2 outline-offset-2', settings.value.theme === theme.id ? 'outline-accent' : 'outline-transparent']}
          aria-hidden="true"
        >
          <span class="flex w-[34%] flex-col gap-1.5 border-r border-line bg-shelf p-2">
            <span class="h-1.5 w-4/5 rounded-full bg-faded/60"></span>
            <span class="h-3 rounded bg-ink/12"></span>
            <span class="h-1.5 w-3/5 rounded-full bg-faded/60"></span>
          </span>
          <span class="flex flex-1 flex-col gap-1.5 p-2.5">
            <span class="h-2.5 w-3/5 rounded-full bg-ink"></span>
            <span class="h-1.5 rounded-full bg-faded/60"></span>
            <span class="h-1.5 w-2/5 rounded-full bg-link"></span>
            <span class="mt-auto h-4 w-10 rounded bg-accent"></span>
          </span>
        </span>
        <span class="mt-1.5 block rounded px-0.5 text-sm text-faded peer-checked:text-ink peer-focus-visible:underline">{theme.name}</span>
      </label>
    {/each}
  </div>
</Setting>
<Setting title={t('interfaceSize')}>
  <Segmented
    label={t('interfaceSize')}
    items={[
      { value: 'small', label: t('small') },
      { value: 'normal', label: t('normal') },
      { value: 'large', label: t('large') },
    ]}
    value={settings.value.interfaceSize}
    onchange={(interfaceSize) => settings.set({ interfaceSize })}
  />
</Setting>
</SettingGroup>
