<script lang="ts">
  import { Avatar, Badge, Button, Input, Select, SettingGroup } from '@recall/ui'
  import { account, type Invite, type Role, type User } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { date, t } from '../../lib/i18n.svelte'

  let users = $state<User[]>([])
  let invites = $state<Invite[]>([])
  let role = $state<Role>('editor')
  let email = $state('')
  const roles = $derived<Record<Role, string>>({ viewer: t('roleViewer'), editor: t('roleEditor'), admin: t('roleAdmin') })

  async function load() {
    ;[users, invites] = await Promise.all([account.users(), account.invites()])
  }
  load().catch((e) => app.fail(e))

  async function act(work: () => Promise<unknown>) {
    try {
      await work()
    } catch (e) {
      app.fail(e)
    }
    await load().catch(() => {})
  }

  const roleItems = $derived((Object.keys(roles) as Role[]).map((value) => ({ value, label: roles[value] })))
  const url = (code: string) => `${location.origin}/auth/login?invite=${code}`

  function invite(event: SubmitEvent) {
    event.preventDefault()
    void act(async () => {
      const { code } = await account.invite(role, email)
      email = ''
      await app.copy(url(code))
    })
  }
</script>

<SettingGroup>
<ul>
    {#each users as user (user.id)}
      <li class="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-ink/7 py-2 first:border-0">
        <Avatar name={user.name} />
        <div class="min-w-0 flex-1 basis-56">
          <div class="flex items-center gap-2"><span class="truncate">{user.name}</span>{#if user.id === app.me?.id}<Badge>{t('you')}</Badge>{/if}{#if user.disabled}<Badge tone="alarm">{t('blocked')}</Badge>{/if}</div>
          {#if user.email !== user.name}<div class="truncate text-sm text-faded">{user.email}</div>{/if}
        </div>
        {#if user.id === app.me?.id}
          <span class="text-faded">{roles[user.role]}</span>
        {:else if user.disabled}
          <Button onclick={() => act(() => account.changeUser(user.id, { disabled: false }))}>{t('unblock')}</Button>
        {:else}
          <Select plain label={user.name} items={roleItems} value={user.role} onchange={(role) => act(() => account.changeUser(user.id, { role }))} />
          <Button onclick={() => act(() => account.changeUser(user.id, { disabled: true }))}>{t('block')}</Button>
        {/if}
      </li>
    {/each}
  </ul>
</SettingGroup>

<SettingGroup label={t('invite')} note={t('inviteHint')}>
  <form class="flex flex-wrap gap-2 py-3" onsubmit={invite}>
    <Input class="flex-1 basis-56" type="email" bind:value={email} label={t('inviteEmail')} />
    <Select label={t('access')} items={roleItems} bind:value={role} />
    <Button variant="main" type="submit">{t('createLink')}</Button>
  </form>
</SettingGroup>
  {#if invites.length}
  <SettingGroup label={t('openInvites')}>
    <ul>
      {#each invites as item (item.code)}
        <li class="flex flex-wrap items-center gap-x-2 border-t border-ink/7 py-1.5 first:border-0">
          <span class="min-w-0 flex-1 basis-56">{item.email ?? t('anyone')}, {roles[item.role].toLowerCase()}, {t('until', { date: date(item.expires_ms) })}</span>
          <Button onclick={() => app.copy(url(item.code))}>{t('copy')}</Button>
          <Button onclick={() => act(() => account.removeInvite(item.code))}>{t('remove')}</Button>
        </li>
      {/each}
    </ul>
  </SettingGroup>
  {/if}

