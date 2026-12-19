<!-- Shortcuts of the application can be changed; those of the editor are in editor/commands.ts. -->
<script lang="ts">
  import { Button, IconButton, Kbd, SettingGroup } from '@recall/ui'
  import { actions, available, keysOf, taken } from '../../lib/actions'
  import { app } from '../../lib/app.svelte'
  import { t, type Key } from '../../lib/i18n.svelte'
  import { EDITOR, pressed, refusal } from '../../lib/keys'
  import { settings } from '../../lib/settings.svelte'

  /** The action that waits for its new shortcut. */
  let waiting = $state<Key | null>(null)
  let problem = $state<{ key: Key; text: string } | null>(null)
  /** A guest can do little, and need not see the rest. */
  const listed = $derived(app.guest ? available() : actions)
  const changed = $derived(Object.keys(settings.value.keys).length > 0)

  function save(key: Key, keys: string | null) {
    const { [key]: _, ...rest } = settings.value.keys
    const usual = actions.find((action) => action.key === key)?.keys ?? ''
    settings.set({ keys: keys === null || keys === usual ? rest : { ...rest, [key]: keys } })
    waiting = problem = null
  }

  function restore(key: Key) {
    const other = taken(actions.find((action) => action.key === key)?.keys ?? '', key)
    if (other && keysOf(other.key)) problem = { key, text: t('keysTaken', { name: t(other.key) }) }
    else save(key, null)
  }

  /** Before anyone else: Escape must not close the window, and the keys must not do their usual thing. */
  function listen(event: KeyboardEvent) {
    const key = waiting
    if (!key) return
    if (event.key === 'Tab') {
      waiting = null
      return
    }
    event.preventDefault()
    event.stopImmediatePropagation()
    if (event.repeat) return
    if (event.key === 'Escape') {
      waiting = problem = null
      return
    }
    const keys = pressed(event)
    if (!keys) return
    if (keys === 'backspace' || keys === 'delete') return save(key, '')
    const bad = refusal(keys)
    const other = taken(keys, key)
    if (bad) problem = { key, text: t(bad) }
    else if (other) problem = { key, text: t('keysTaken', { name: t(other.key) }) }
    else save(key, keys)
  }

  const fixed: [Key, [Key, string][]][] = [
    ['keysText', (['bold', 'italic', 'strike', 'inlineCode', 'undo', 'redo'] as const).map((key) => [key, EDITOR[key]])],
    [
      'keysBlocks',
      [
        ['slash', '/'],
        ['brackets', '[+['],
        ...(['text', 'heading1', 'heading2', 'heading3'] as const).map((key): [Key, string] => [key, EDITOR[key]]),
        ['lineBreak', 'shift+enter'],
        ['indent', 'tab'],
        ['outdent', 'shift+tab'],
        ['moveUp', 'alt+up'],
        ['moveDown', 'alt+down'],
      ],
    ],
  ]
</script>

<svelte:window onkeydowncapture={listen} />

<div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 pb-4">
  <p class="flex-1 basis-60 text-pretty text-faded">{t('keysHint')}</p>
  {#if changed}<Button variant="soft" onclick={() => ((problem = null), settings.set({ keys: {} }))}>{t('keysReset')}</Button>{/if}
</div>
<SettingGroup label={t('keysApp')}>
  <ul>
    {#each listed as { key } (key)}
      {const keys = $derived(keysOf(key))}
      <li class="border-t border-ink/7 first:border-0">
        <div class="flex min-h-9 items-center justify-between gap-4">
          <span class="min-w-0 flex-1 truncate">{t(key)}</span>
          {#if key in settings.value.keys && waiting !== key}
            <IconButton icon="restore" label={t('keysRestore')} class="text-faded" onclick={() => restore(key)} />
          {/if}
          <button
            class={['-mr-1.5 flex h-7 min-w-14 items-center justify-end rounded px-1.5 text-sm hover:bg-ink/6', waiting === key ? 'bg-ink/8' : 'text-faded']}
            aria-label={t('keysChange', { name: t(key) })}
            onclick={() => ((waiting = waiting === key ? null : key), (problem = null))}
            onblur={() => waiting === key && (waiting = null)}
          >
            {#if waiting === key}{t('keysPress')}{:else if keys}<Kbd {keys} />{:else}{t('keysNone')}{/if}
          </button>
        </div>
        {#if problem?.key === key}<p class="pb-2 text-right text-sm text-alarm" role="alert">{problem.text}</p>{/if}
      </li>
    {/each}
  </ul>
</SettingGroup>
{#each app.guest && !app.editable ? [] : fixed as [name, keys] (name)}
  <SettingGroup label={t(name)}>
    <dl>
      {#each keys as [what, key] (what)}
        <div class="flex h-9 items-center justify-between gap-4 border-t border-ink/7 first:border-0">
          <dt>{t(what)}</dt>
          <dd class="flex"><Kbd keys={key} /></dd>
        </div>
      {/each}
    </dl>
  </SettingGroup>
{/each}
