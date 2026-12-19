<script lang="ts">
  import { Button, IconButton } from '@recall/ui'
  import { languages, t, type Key, type Language } from '../lib/i18n.svelte'
  import { app } from '../lib/app.svelte'
  import { settings } from '../lib/settings.svelte'
  import Logo from '../lib/Logo.svelte'

  let { problem }: { problem: Key | null } = $props()
  const next = encodeURIComponent(location.pathname)
</script>

<main class="relative flex min-h-dvh flex-col justify-between p-6 sm:p-10">
  <div class="flex items-center gap-2 text-xl font-semibold">
    <Logo />Recall
    <IconButton icon={settings.dark ? 'sun' : 'moon'} label={t(settings.dark ? 'toLight' : 'toDark')} class="ml-auto text-faded" onclick={() => settings.switchMode()} />
  </div>
  <img src="/peek.svg" draggable="false" alt="" width="302" height="240" class="select-none pointer-events-none absolute bottom-20 right-4 h-auto w-44 sm:bottom-0 sm:right-10 sm:w-80 lg:w-[28rem]" />
  <div class="relative max-w-md">
    <h1 class="text-balance text-3xl font-semibold leading-tight tracking-tight sm:text-4xl">{t('signInHint')}</h1>
    {#if problem}<p class="mt-5 text-alarm" role="alert">{t(problem)}</p>{/if}
    <Button variant="main" class="mt-7 px-6" href="/auth/login?next={next}">{t('signIn')}</Button>
  </div>
  <div class="relative flex gap-4 text-sm">
    {#each Object.entries(languages) as [code, name] (code)}
      <button class={settings.value.language === code ? 'underline underline-offset-4' : 'text-faded'} onclick={() => settings.set({ language: code as Language })}>{name}</button>
    {/each}
    <button class="text-faded hover:underline" onclick={() => app.openSettings('about')}>{t('about')}</button>
  </div>
</main>
