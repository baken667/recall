import { account, ApiError, Content, type Me, type PageTitle, type Project } from './api'
import { chain, inside } from './folders'
import { chooseFiles, download, openDownload, PICTURES } from './files'
import { role, t, type Key } from './i18n.svelte'
import {
  entries,
  fileName,
  inBatches,
  isPicture,
  isRecallArchive,
  markdownFile,
  pack,
  pagesOf,
  picturesIn,
  relink,
  uploaded,
  withoutRoot,
  type Entry,
} from './markdown-files'
import { settings } from './settings.svelte'
import { Page } from '../wasm/recall_wasm'

/** These addresses open a section of the settings. */
const PANELS = ['about', 'legal', 'people', 'projects', 'settings']
/** `missing` is an address where there is nothing. */
type View = { name: 'home' | 'missing' | 'journal' } | { name: 'page'; id: string } | { name: 'graph'; around?: string } | { name: 'tags'; tag?: string }

const LAST_PROJECT = 'project'
const RECENT = 8

/** What a dialog asks about a page or a folder. */
export type Task =
  | { kind: 'renamePage' | 'movePage' | 'deletePage'; page: PageTitle }
  | { kind: 'newFolder' | 'renameFolder' | 'moveFolder' | 'deleteFolder'; folder: string }

function decode(part: string): string {
  try {
    return decodeURIComponent(part)
  } catch {
    return part
  }
}

class App {
  me = $state<Me | null>(null)
  projects = $state<Project[]>([])
  /** Not set for the holder of a link. */
  project = $state<Project | null>(null)
  pages = $state<PageTitle[]>([])
  folders = $state<string[]>([])
  /** Folders that show what is inside. */
  open = $state<string[]>([])
  view = $state<View>({ name: 'home' })
  /** The section of the settings; empty while nothing is chosen, `null` when they are closed. */
  panel = $state<string | null>(null)
  /** The settings were opened from here, so going back closes them. */
  private pushed = false
  task = $state<Task | null>(null)
  asking = $state(false)
  notice = $state<string | null>(null)
  /** The page on the screen, with what is not saved yet. */
  /** The open page can be changed. */
  editable = $state(false)
  shown: { id: string; text: () => string; save: () => Promise<void> } | null = null
  searching = $state(false)
  /** What the search begins with. */
  searchFor = ''
  /** The link of a guest cannot be opened. */
  broken = $state(false)
  /** Ids of pages this person opened here, the last one first. */
  private visited = $state<string[]>([])
  /** Pages of the project that is open now. */
  content = $state.raw<Content>(Content.ofProject(''))
  readonly guest: boolean
  private token: string | null
  private timer: ReturnType<typeof setTimeout> | undefined

  constructor() {
    this.token = /^\/s\/([\w-]+)/.exec(location.pathname)?.[1] ?? null
    this.guest = this.token !== null
    const name = location.pathname.slice(1)
    if (PANELS.includes(name)) history.replaceState(null, '', name === 'settings' ? '/#settings' : `/#settings/${name}`)
    this.readPanel()
    addEventListener('popstate', () => void this.route())
  }

  private root(project = this.project?.id): string {
    return this.token ? `/s/${this.token}` : `/w/${project}`
  }

  private readPanel() {
    const [, section] = /^#settings(?:\/(.*))?$/.exec(location.hash) ?? []
    this.panel = location.hash.startsWith('#settings') ? (section ?? '') : null
    if (this.panel === null) this.pushed = false
  }

  /** Over whatever is open now. The address can be sent to someone. */
  openSettings(section = '') {
    const address = section ? `#settings/${section}` : '#settings'
    if (this.panel === null) {
      history.pushState(null, '', address)
      this.pushed = true
    } else history.replaceState(null, '', address)
    this.panel = section
  }

  closeSettings() {
    if (this.pushed) history.back()
    else history.replaceState(null, '', location.pathname)
    this.pushed = false
    this.panel = null
  }

  ask(task: Task) {
    this.task = task
    this.asking = true
  }

  /** Shows what the address bar says. */
  private async route() {
    this.readPanel()
    const path = location.pathname.replace(/(.)\/$/, '$1')
    if (path === '/journal') {
      this.view = { name: 'journal' }
      return
    }
    const [, base, id, page, graph, around, tags, tag] =
      /^\/([ws])\/([^/]+)(?:\/p\/([\w-]+)|\/(graph)(?:\/([\w-]+))?|\/(tags)(?:\/([^/]+))?)?$/.exec(path) ?? []
    if ((path !== '/' && !base) || (graph && this.guest)) {
      this.view = { name: 'missing' }
      return
    }
    if (!this.guest) {
      const known = (wanted: string | null) => this.projects.find((p) => p.id === wanted)
      const project = id ? known(decodeURIComponent(id)) : (known(localStorage.getItem(LAST_PROJECT)) ?? this.projects[0])
      if (project) await this.enter(project)
      else if (id) {
        this.view = { name: 'missing' }
        return
      }
    }
    if (graph) {
      this.view = { name: 'graph', around }
      return
    }
    if (tags) {
      this.view = { name: 'tags', tag: tag && decode(tag) }
      return
    }
    const last = this.recent[0]
    if (path === '/' && last && settings.value.start === 'last') {
      history.replaceState(null, '', this.pageUrl(last.id) + location.hash)
      this.view = { name: 'page', id: last.id }
      return
    }
    this.view = page ? { name: 'page', id: page } : { name: 'home' }
  }

  private async enter(project: Project) {
    if (this.project?.id === project.id) return
    this.project = project
    this.pages = []
    this.folders = []
    this.content = Content.ofProject(project.id)
    this.visited = this.readList('recent')
    this.open = this.readList('folders')
    localStorage.setItem(LAST_PROJECT, project.id)
    await this.refresh().catch((e) => this.fail(e))
  }

  private key(list: 'recent' | 'folders') {
    return `${list}:${this.token ?? this.project?.id}`
  }

  private readList(list: 'recent' | 'folders'): string[] {
    try {
      const items: unknown = JSON.parse(localStorage.getItem(this.key(list)) ?? '[]')
      return Array.isArray(items) ? items : []
    } catch {
      return []
    }
  }

  visit(id: string) {
    this.visited = [id, ...this.visited.filter((other) => other !== id)].slice(0, RECENT)
    localStorage.setItem(this.key('recent'), JSON.stringify(this.visited))
  }

  private setOpen(folders: string[]) {
    this.open = folders
    localStorage.setItem(this.key('folders'), JSON.stringify(folders))
  }

  toggle(folder: string, open = !this.open.includes(folder)) {
    this.setOpen(open ? [...new Set([...this.open, folder])] : this.open.filter((path) => path !== folder))
  }

  /** Opens the folder and all above it. */
  reveal(folder: string) {
    const closed = chain(folder).filter((path) => !this.open.includes(path))
    if (closed.length) this.setOpen([...this.open, ...closed])
  }

  get recent(): PageTitle[] {
    return this.visited.flatMap((id) => this.pages.find((page) => page.id === id) ?? [])
  }

  go(path: string) {
    history.pushState(null, '', path)
    void this.route()
  }

  /** For links: opens them without loading the application again. */
  follow(event: MouseEvent) {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
    event.preventDefault()
    this.go((event.currentTarget as HTMLAnchorElement).pathname)
  }

  pageUrl(id: string, project?: string): string {
    return `${this.root(project)}/p/${id}`
  }

  openPage(id: string) {
    this.go(this.pageUrl(id))
  }

  /** The whole project, or only what is around one page. */
  openGraph(around?: string) {
    this.go(`${this.root()}/graph${around ? `/${around}` : ''}`)
  }

  tagUrl(tag?: string): string {
    return `${this.root()}/tags${tag ? `/${encodeURIComponent(tag)}` : ''}`
  }

  openTag(tag?: string) {
    this.go(this.tagUrl(tag))
  }

  openSearch(text = '') {
    this.searchFor = text
    if (this.panel !== null) this.closeSettings()
    this.searching = true
  }

  openProject(id: string) {
    this.go(this.root(id))
  }

  home() {
    this.go(this.root())
  }

  async start() {
    try {
      if (this.token) {
        this.content = Content.ofLink(this.token)
        this.visited = this.readList('recent')
        await this.refresh()
        // A link to one page opens it at once.
        if (this.pages.length === 1 && !location.pathname.includes('/p/'))
          history.replaceState(null, '', this.pageUrl(this.pages[0]!.id))
      } else {
        ;[this.me, this.projects] = await Promise.all([account.me(), account.projects()])
        settings.signIn(this.me.settings)
        // People and the journal belong to no project, but the list of pages needs one.
        const last = localStorage.getItem(LAST_PROJECT)
        const first = this.projects.find((p) => p.id === last) ?? this.projects[0]
        if (first && !location.pathname.startsWith('/w/')) await this.enter(first)
      }
      await this.route()
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) this.broken = true
      else if (!(e instanceof ApiError && e.status === 401)) this.fail(e)
    }
  }

  async refreshProjects() {
    this.projects = await account.projects()
    const current = this.projects.find((p) => p.id === this.project?.id)
    if (current) this.project = current
    // The open project was deleted, and its address leads nowhere.
    else if (this.projects[0]) {
      await this.enter(this.projects[0])
      if (!location.pathname.startsWith('/w/')) return
      history.replaceState(null, '', this.root() + location.hash)
      this.pushed = false
      this.view = { name: 'home' }
    }
  }

  /** A role in words; other details are titles and stay as they are. */
  detail(text: string): string {
    return role(text) ?? text
  }

  /** Tags typed on the open page, before the list of pages is asked for again. */
  setTags(id: string, tags: string[]) {
    const page = this.pages.find((page) => page.id === id)
    if (page && (page.tags ?? []).join(' ') !== tags.join(' ')) page.tags = tags
  }

  async refresh() {
    const content = this.content
    const [pages, folders] = await Promise.all([content.pages(), content.folders()])
    if (content !== this.content) return
    this.folders = folders
    this.pages = pages.sort((a, b) => a.title.localeCompare(b.title, undefined, { numeric: true }))
  }

  find(title: string): PageTitle | undefined {
    const name = title.trim().toLowerCase()
    return this.pages.find((page) => page.title.toLowerCase() === name)
  }

  /** The page on the screen. */
  get current(): PageTitle | null {
    const { view } = this
    return (view.name === 'page' && this.pages.find((page) => page.id === view.id)) || null
  }

  get canSearch(): boolean {
    return !this.guest || this.pages.length > 1
  }

  get canManage(): boolean {
    return !this.guest && this.me !== null && this.me.role !== 'viewer'
  }

  get isAdmin(): boolean {
    return this.me?.role === 'admin'
  }

  /** The folder of the page that is open now. */
  get folder(): string {
    return this.current?.folder ?? ''
  }

  async create(title = t('untitled'), folder = settings.value.newPages === 'current' ? this.folder : ''): Promise<PageTitle | null> {
    try {
      const page = await this.content.create(title, folder)
      await this.refresh()
      this.reveal(folder)
      return page
    } catch (e) {
      this.fail(e)
      return null
    }
  }

  /** In a folder, or where the settings say. */
  async newPage(folder?: string) {
    const page = await this.create(undefined, folder)
    if (page) this.openPage(page.id)
  }

  async movePage(page: PageTitle, folder: string) {
    if (page.folder === folder) return
    await this.content.move(page.id, folder)
    await this.refresh()
    this.reveal(folder)
  }

  /** Renames the folder or puts it into another one; what is inside goes with it. */
  async moveFolder(from: string, to: string) {
    if (from === to) return
    await this.content.moveFolder(from, to)
    const moved = (path: string) => (path === from || path.startsWith(`${from}/`) ? to + path.slice(from.length) : path)
    this.setOpen(this.open.map(moved))
    await this.refresh()
    this.reveal(to.slice(0, Math.max(0, to.lastIndexOf('/'))))
  }

  async createFolder(parent: string, name: string) {
    const path = inside(parent, name)
    await this.content.createFolder(path)
    await this.refresh()
    this.reveal(path)
  }

  /** One file. Its pictures stay on the server unless they are asked for. */
  async exportMarkdown({ id, title }: PageTitle, withPictures = false) {
    try {
      const text = this.shown?.id === id ? this.shown.text() : new Page(await this.content.document(id)).body()
      const found = uploaded(text)
      const pictures = new Map<string, Uint8Array>()
      if (withPictures)
        for (const path of found) {
          // A picture that is gone must not stop the rest.
          const picture = await this.content.file(`/${path}`).catch(() => null)
          if (picture) pictures.set(path, new Uint8Array(await picture.arrayBuffer()))
        }
      const { name, data, type } = withPictures
        ? pack(fileName(title), text, pictures)
        : markdownFile(fileName(title), text, (src) => location.origin + this.content.fileUrl(src))
      download(name, new Blob([data as Uint8Array<ArrayBuffer>], { type }))
      if (found.length && !withPictures) this.say(t('picturesStay'))
    } catch (e) {
      this.fail(e)
    }
  }

  async exportPdf({ id, title }: PageTitle) {
    this.hold(t('makingPdf'))
    try {
      // The server makes it from what is saved.
      if (this.shown?.id === id) await this.shown.save()
      download(`${fileName(title)}.pdf`, await this.content.pdf(id))
      this.notice = null
    } catch (e) {
      if (e instanceof ApiError && e.status === 413) this.say(t('pdfTooLarge'))
      else this.fail(e)
    }
  }

  exportProject(id: string, format: 'recall' | 'markdown') {
    this.say(t('makingArchive'))
    openDownload(account.exportUrl(id, format))
  }

  /** An archive of Recall, or Markdown files, which get a project of their own. */
  async importProject() {
    const files = await chooseFiles(`.zip,.md,.markdown,${PICTURES}`, true)
    if (!files.length) return
    this.hold(t('importing'))
    try {
      const archive = files.length === 1 && (await isRecallArchive(files[0]!)) ? files[0]! : null
      if (archive) {
        const project = await account.importProject(archive)
        await this.refreshProjects()
        this.openProject(project.id)
        this.say(t('projectImported', { name: project.name }))
        return
      }
      const { name, found } = withoutRoot(await entries(files))
      if (!pagesOf(found.map(({ path }) => path)).length) return this.say(t('nothingToImport'))
      const wanted = (name || files[0]!.name.replace(/\.[^.]+$/, '')).slice(0, 54).trim() || t('newProject')
      const project = await this.createFree(wanted)
      const { message } = await this.bring(found, '', Content.ofProject(project.id))
      await this.refreshProjects()
      this.openProject(project.id)
      this.say(message)
    } catch (e) {
      this.failImport(e)
    }
  }

  private async createFree(name: string): Promise<Project> {
    const taken = new Set(this.projects.map((project) => project.name.toLowerCase()))
    let free = name
    for (let n = 2; taken.has(free.toLowerCase()); n++) free = `${name} ${n}`
    return account.createProject(free)
  }

  private failImport(e: unknown) {
    if (e instanceof ApiError && e.status === 413) this.say(t('archiveTooLarge'))
    else if (e instanceof ApiError) this.fail(e)
    else {
      console.error(e)
      this.say(t('bad_archive'))
    }
  }

  async savePicture(src: string, name: string) {
    if (!src.startsWith('/files/')) {
      window.open(src, '_blank', 'noopener,noreferrer')
      return
    }
    try {
      download(fileName(name || t('image')) + src.slice(src.lastIndexOf('.')), await this.content.file(src))
    } catch (e) {
      this.fail(e)
    }
  }

  /** Pages from files, with the pictures that were chosen along with them. */
  async importMarkdown(folder: string) {
    const files = await chooseFiles(`.md,.markdown,.zip,${PICTURES}`, true)
    if (!files.length) return
    const content = this.content
    this.hold(t('importing'))
    try {
      if (await isRecallArchive(files[0]!)) return this.say(t('wholeProject'))
      const { added, message } = await this.bring(await entries(files), folder, content)
      this.say(message)
      if (content !== this.content) return
      await this.refresh()
      if (folder) this.reveal(folder)
      const only = added.length === 1 && this.find(added[0]!)
      if (only) this.openPage(only.id)
    } catch (e) {
      this.failImport(e)
    }
  }

  private async bring(files: Entry[], folder: string, content: Content): Promise<{ added: string[]; message: string }> {
    const found = new Map(files.map(({ path, data }) => [path, data]))
    const pages = pagesOf([...found.keys()])
    if (!pages.length) return { added: [], message: t('nothingToImport') }
    const paths = [...found.keys()].filter(isPicture)
    const texts = new Map(pages.map(({ path }) => [path, new TextDecoder().decode(found.get(path)).replace(/\r\n?/g, '\n')]))
    const pictures = new Map<string, string>()
    let lost = 0
    for (const path of new Set(pages.flatMap((page) => picturesIn(texts.get(page.path)!, page.path, paths))))
      try {
        pictures.set(path, await content.upload(new Blob([found.get(path) as Uint8Array<ArrayBuffer>])))
      } catch (e) {
        // Not a picture inside, or too large: the page is worth more.
        if (!(e instanceof ApiError && [413, 415].includes(e.status))) throw e
        lost++
      }
    const ready = pages.map((page) => ({
      title: page.title,
      folder: page.folder ? inside(folder, page.folder) : folder,
      text: relink(texts.get(page.path)!, page.path, pictures, pages),
    }))
    const taken: string[] = []
    for (const batch of inBatches(ready)) taken.push(...(await content.importPages(batch)))
    const answer = [t('imported', { n: ready.length - taken.length })]
    if (taken.length) answer.push(t('importTaken', { titles: taken.slice(0, 5).join(', ') + (taken.length > 5 ? '…' : '') }))
    if (lost) answer.push(t('importLost', { n: lost }))
    return { added: ready.map((page) => page.title).filter((title) => !taken.includes(title)), message: answer.join(' ') }
  }

  /** Stays until something else is said. */
  private hold(text: string) {
    clearTimeout(this.timer)
    this.notice = text
  }

  say(text: string) {
    this.notice = text
    clearTimeout(this.timer)
    this.timer = setTimeout(() => (this.notice = null), 5000)
  }

  fail(error: unknown) {
    console.error(error)
    const code: Key = error instanceof ApiError ? error.code : 'internal'
    this.say(t(code))
  }

  async copy(text: string) {
    // Browsers may refuse if too much time has passed since the click.
    const done = await navigator.clipboard.writeText(text).then(
      () => true,
      () => false,
    )
    this.say(t(done ? 'copied' : 'notCopied'))
  }
}

export const app = new App()
