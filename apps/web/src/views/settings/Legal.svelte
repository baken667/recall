<!-- Open to everyone, signed in or not. The AGPL asks for the source code and the lack of warranty to be named. -->
<script lang="ts">
  import { Setting, SettingGroup } from '@recall/ui'
  import { account, type About } from '../../lib/api'
  import { t } from '../../lib/i18n.svelte'

  let about = $state<About | null>(null)
  account.about().then(
    (found) => (about = found),
    () => {},
  )
</script>

{#snippet link(href: string, text: string)}
  <a class="text-link hover:underline" {href} target="_blank" rel="noreferrer">{text}</a>
{/snippet}

<SettingGroup>
{#if about?.privacy || about?.terms}
  <Setting title={t('ownerDocs')} wide>
    <ul class="space-y-1">
      {#if about.privacy}<li>{@render link(about.privacy, t('privacy'))}</li>{/if}
      {#if about.terms}<li>{@render link(about.terms, t('terms'))}</li>{/if}
    </ul>
  </Setting>
{/if}
<Setting title={t('license')} wide>
  <p class="text-pretty">{t('licenseText')}</p>
  <p class="mt-2">{@render link('/license.txt', t('licenseLink'))}</p>
</Setting>
<Setting title={t('sourceCode')} wide>
  {#if about?.source}
    <p class="text-pretty">{t('sourceText')}</p>
    <p class="mt-2 break-all">{@render link(about.source, about.source)}</p>
  {:else}
    <p class="text-pretty">{t('sourceAsk')}</p>
  {/if}
</Setting>
<Setting title={t('warranty')} wide><p class="text-pretty">{t('warrantyText')}</p></Setting>
<Setting title={t('yourData')} wide>
  <p class="text-pretty">{t('yourDataText')}</p>
  <p class="mt-2 text-pretty">{t('yourDataBrowser')}</p>
</Setting>
<Setting title={t('thirdParty')} wide>
  <p class="text-pretty">{t('thirdPartyText')}</p>
  <p class="mt-2">{@render link('/third-party.txt', t('thirdPartyLink'))}</p>
</Setting>
</SettingGroup>
