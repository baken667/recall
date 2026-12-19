// What can be done from anywhere: by a shortcut or by its name in search.
import { themes, type IconName } from '@recall/ui'
import { app } from './app.svelte'
import { github } from './github'
import type { Key } from './i18n.svelte'
import { settings } from './settings.svelte'

export interface Action {
  key: Key
  icon: IconName
  /** The shortcut until a person chooses another one. */
  keys?: string
  /** Works over the settings too. */
  over?: boolean
  allowed?: () => boolean
  run: () => unknown
}

const member = () => app.me !== null
const editor = () => app.canManage && app.project !== null
const admin = () => app.isAdmin
const onPage = () => app.current !== null
const ownPage = () => app.canManage && onPage()
const ask = (kind: 'renamePage' | 'movePage' | 'deletePage') => () => app.ask({ kind, page: app.current! })
const section = (id: string) => () => app.openSettings(id)

function nextTheme() {
  const at = themes.findIndex((theme) => theme.id === settings.value.theme)
  const next = themes[(at + 1) % themes.length]!
  settings.set({ theme: next.id })
  app.say(next.name)
}

export const actions: Action[] = [
  { key: 'search', icon: 'search', keys: 'mod+k', over: true, allowed: () => app.canSearch, run: () => app.openSearch() },
  { key: 'newPage', icon: 'pagePlus', keys: 'mod+alt+n', allowed: editor, run: () => app.newPage() },
  { key: 'newFolder', icon: 'folderPlus', keys: 'mod+alt+shift+n', allowed: editor, run: () => app.ask({ kind: 'newFolder', folder: '' }) },
  { key: 'renamePage', icon: 'pencil', keys: 'f2', allowed: ownPage, run: ask('renamePage') },
  { key: 'movePage', icon: 'folderMove', keys: 'mod+alt+v', allowed: ownPage, run: ask('movePage') },
  { key: 'deletePage', icon: 'trash', keys: 'mod+alt+backspace', allowed: ownPage, run: ask('deletePage') },
  { key: 'exportMarkdown', icon: 'download', allowed: onPage, run: () => app.exportMarkdown(app.current!) },
  { key: 'exportPdf', icon: 'page', allowed: onPage, run: () => app.exportPdf(app.current!) },
  { key: 'importMarkdown', icon: 'upload', allowed: editor, run: () => app.importMarkdown('') },
  { key: 'goHome', icon: 'home', allowed: member, run: () => app.home() },
  { key: 'graph', icon: 'graph', keys: 'mod+alt+g', allowed: member, run: () => app.openGraph() },
  { key: 'tags', icon: 'tag', allowed: () => app.canSearch, run: () => app.openTag() },
  { key: 'journal', icon: 'clock', keys: 'mod+alt+y', allowed: editor, run: () => app.go('/journal') },
  { key: 'toggleSidebar', icon: 'sidebar', keys: 'mod+\\', run: () => settings.set({ sidebar: !settings.value.sidebar }) },
  { key: 'switchMode', icon: 'moon', keys: 'mod+shift+l', over: true, run: () => settings.switchMode() },
  { key: 'nextTheme', icon: 'palette', keys: 'mod+alt+shift+l', over: true, run: nextTheme },
  { key: 'settings', icon: 'settings', keys: 'mod+,', over: true, run: () => app.openSettings() },
  { key: 'shortcuts', icon: 'keyboard', keys: 'mod+/', over: true, run: section('shortcuts') },
  { key: 'reportProblem', icon: 'bug', over: true, run: () => open(github.issues, '_blank', 'noreferrer') },
  { key: 'projectSettings', icon: 'project', keys: 'mod+shift+,', over: true, allowed: admin, run: section('project') },
  { key: 'projects', icon: 'folders', keys: 'mod+alt+o', over: true, allowed: admin, run: section('projects') },
]

const allowed = (action: Action) => action.allowed?.() ?? true

export const available = () => actions.filter(allowed)

/** The shortcut in use. Empty if the person took it away. */
export const keysOf = (key: Key): string => settings.value.keys[key] ?? actions.find((action) => action.key === key)?.keys ?? ''

export const taken = (keys: string, except: Key): Action | undefined =>
  actions.find((action) => action.key !== except && keysOf(action.key) === keys)

/** True if the shortcut means something now. */
export function act(keys: string): boolean {
  const action = actions.find((action) => keysOf(action.key) === keys)
  if (!action || !allowed(action) || app.asking) return false
  if (!action.over && (app.panel !== null || app.searching)) return false
  void action.run()
  return true
}
