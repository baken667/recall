<!-- Who of those with an account can open a project. -->
<script lang="ts">
  import { Avatar, Button } from '@recall/ui'
  import { account, type Project, type User } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { t } from '../../lib/i18n.svelte'

  let { project }: { project: Project } = $props()
  let users = $state<User[]>([])
  // svelte-ignore state_referenced_locally
  let closed = $state(!!project.members)
  // svelte-ignore state_referenced_locally
  let chosen = $state<string[]>(project.members ?? [])
  const changed = $derived(
    closed !== !!project.members || (closed && chosen.toSorted().join() !== (project.members ?? []).toSorted().join()),
  )

  account.users().then(
    (all) => (users = all.filter((user) => user.role !== 'admin' && !user.disabled)),
    (e) => app.fail(e),
  )

  async function save(event: SubmitEvent) {
    event.preventDefault()
    try {
      await account.setMembers(project.id, closed ? $state.snapshot(chosen) : null)
      await app.refreshProjects()
      app.say(t('saved'))
    } catch (e) {
      app.fail(e)
    }
  }
</script>

<form onsubmit={save}>
  <fieldset>
    <legend class="sr-only">{t('whoCanOpen')}</legend>
    <label class="flex items-center gap-2.5 py-1"><input type="radio" class="size-4 accent-accent" bind:group={closed} value={false} />{t('everyone')}</label>
    <label class="flex items-center gap-2.5 py-1"><input type="radio" class="size-4 accent-accent" bind:group={closed} value={true} />{t('chosen')}</label>
  </fieldset>
  {#if closed}
    <ul class="ml-6.5 mt-1 max-h-60 overflow-y-auto">
      {#each users as user (user.id)}
        <li>
          <label class="flex items-center gap-2.5 py-1">
            <input type="checkbox" class="size-4 flex-none accent-accent" bind:group={chosen} value={user.id} />
            <Avatar name={user.name} />
            <span class="min-w-0 truncate">{user.name}{#if user.email !== user.name}<span class="text-faded">{` ${user.email}`}</span>{/if}</span>
          </label>
        </li>
      {/each}
    </ul>
    <p class="ml-6.5 mt-1 text-sm text-faded">{t('chosenHint')}</p>
  {/if}
  {#if changed}<Button variant="main" type="submit" class="mt-3">{t('save')}</Button>{/if}
</form>
