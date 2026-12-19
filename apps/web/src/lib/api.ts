import type { Key } from './i18n.svelte'

export type Role = 'viewer' | 'editor' | 'admin'

export interface Me {
  id: string
  name: string
  email: string
  role: Role
  /** False when the server runs without sign-in. */
  accounts: boolean
  /** Kept as they were sent. */
  settings: unknown
}
export interface About {
  version: string
  source: string | null
  privacy: string | null
  terms: string | null
}
export interface Project {
  id: string
  name: string
  /** For administrators. `null` means everyone. */
  members?: string[] | null
  /** For administrators. It cannot be deleted. */
  default?: boolean
}
export interface DeletedProject {
  id: string
  name: string
  until_ms: number
}
export interface PageTitle {
  id: string
  title: string
  /** A path such as `Work/Plans`, empty at the top level. */
  folder: string
  /** Without `#`; not there if the page has none. */
  tags?: string[]
}
export interface PageInfo {
  id: string
  title: string
  version: string
  edit: boolean
  manage: boolean
  links: { outgoing: boolean; relation: string; title: string; id: string | null }[]
}
export interface Found {
  id: string
  title: string
  path: string
  text: string
}
export interface User {
  id: string
  name: string
  email: string
  role: Role
  disabled: boolean
}
/** A link from one page to another. */
export interface Arrow {
  from: string
  /** `null` if there is no such page. */
  to: string | null
  title: string
  relation: string
}
export interface Invite {
  code: string
  role: Role
  email: string | null
  expires_ms: number
}
export interface Share {
  token: string
  edit: boolean
  expires_ms: number | null
}

export interface JournalRecord {
  id: string
  at_ms: number
  who: { source: 'user' | 'link' | 'cli' | 'mcp'; name: string }
  action: string
  project?: string
  page?: string
  subject: string
  detail?: string
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: Key,
  ) {
    super(code)
  }
}

/** Zero waits as long as it takes. */
async function send(path: string, init: RequestInit = {}, timeout = 60_000): Promise<Response> {
  let response
  try {
    response = await fetch(path, { ...init, ...(timeout && { signal: AbortSignal.timeout(timeout) }) })
  } catch {
    throw new ApiError(0, 'offline')
  }
  if (response.ok) return response
  if (response.status === 413) throw new ApiError(413, 'too_large')
  const body = await response.json().catch(() => ({}))
  throw new ApiError(response.status, body.error ?? (response.status >= 502 ? 'offline' : 'internal'))
}

async function json<T>(method: string, path: string, body?: unknown, init?: RequestInit): Promise<T> {
  const response = await send(path, {
    ...init,
    method,
    ...(body !== undefined && { body: JSON.stringify(body), headers: { 'content-type': 'application/json' } }),
  })
  return (response.status === 204 ? undefined : await response.json()) as T
}

/** Pages, for a member or for the holder of a link. */
export class Content {
  private constructor(private base: string) {}

  static ofProject = (id: string) => new Content(`/v1/projects/${id}`)
  static ofLink = (token: string) => new Content(`/v1/shared/${token}`)

  pages = () => json<PageTitle[]>('GET', `${this.base}/pages`)
  page = (id: string) => json<PageInfo>('GET', `${this.base}/pages/${id}`)
  create = (title: string, folder: string) => json<PageTitle>('POST', `${this.base}/pages`, { title, folder })
  rename = (id: string, title: string) => json<void>('PATCH', `${this.base}/pages/${id}`, { title })
  move = (id: string, folder: string) => json<void>('PATCH', `${this.base}/pages/${id}`, { folder })
  folders = () => json<string[]>('GET', `${this.base}/folders`)
  createFolder = (path: string) => json<void>('POST', `${this.base}/folders`, { path })
  moveFolder = (from: string, to: string) => json<void>('PATCH', `${this.base}/folders`, { from, to })
  removeFolder = (path: string) => json<void>('DELETE', `${this.base}/folders?path=${encodeURIComponent(path)}`)
  /** Titles that were taken. */
  importPages = (pages: { title: string; folder: string; text: string }[]) =>
    json<string[]>('POST', `${this.base}/import`, pages)
  remove = (id: string) => json<void>('DELETE', `${this.base}/pages/${id}`)
  search = (q: string) => json<Found[]>('GET', `${this.base}/search?q=${encodeURIComponent(q)}`)

  async document(id: string): Promise<Uint8Array> {
    return new Uint8Array(await (await send(`${this.base}/pages/${id}/doc`)).arrayBuffer())
  }

  async update(id: string, update: Uint8Array): Promise<void> {
    await send(`${this.base}/pages/${id}/updates`, {
      method: 'POST',
      body: update as Uint8Array<ArrayBuffer>,
      headers: { 'content-type': 'application/octet-stream' },
    })
  }

  renameTag = (from: string, to: string) => json<void>('PATCH', `${this.base}/tags`, { from, to })
  links = () => json<Arrow[]>('GET', `${this.base}/links`)
  pdf = async (id: string) => (await send(`${this.base}/pages/${id}/pdf`, {}, 180_000)).blob()

  async file(src: string): Promise<Blob> {
    return (await send(this.fileUrl(src))).blob()
  }

  async upload(file: Blob): Promise<string> {
    if (file.size > 20 * 1024 * 1024) throw new ApiError(413, 'too_large')
    const response = await send(`${this.base}/files`, { method: 'POST', body: file })
    return `/files/${(await response.json()).name}`
  }

  fileUrl = (src: string) => (src.startsWith('/files/') ? this.base + src : src)
}

export const account = {
  me: () => json<Me>('GET', '/v1/me'),
  about: () => json<About>('GET', '/v1/about'),
  /** Reaches the server even if the page is closed right away. */
  saveSettings: (settings: object) => json<void>('PUT', '/v1/settings', settings, { keepalive: true }),
  signOut: () => json<void>('POST', '/auth/logout'),
  projects: () => json<Project[]>('GET', '/v1/projects'),
  createProject: (name: string) => json<Project>('POST', '/v1/projects', { name }),
  renameProject: (id: string, name: string) => json<void>('PATCH', `/v1/projects/${id}`, { name }),
  deleteProject: (id: string) => json<void>('DELETE', `/v1/projects/${id}`),
  setMembers: (id: string, members: string[] | null) => json<void>('PUT', `/v1/projects/${id}/members`, { members }),
  exportUrl: (id: string, format: 'recall' | 'markdown') => `/v1/projects/${id}/export?format=${format}`,
  /** Always makes a new project. */
  importProject: async (archive: Blob): Promise<Project> =>
    (await send('/v1/import-project', { method: 'POST', body: archive, headers: { 'content-type': 'application/zip' } }, 0)).json(),
  deletedProjects: () => json<DeletedProject[]>('GET', '/v1/deleted-projects'),
  restoreProject: (id: string) => json<void>('POST', `/v1/deleted-projects/${id}`),
  journal: (before: string | null) =>
    json<{ records: JournalRecord[]; next: string | null }>('GET', `/v1/journal${before ? `?before=${before}` : ''}`),
  users: () => json<User[]>('GET', '/v1/users'),
  changeUser: (id: string, change: Partial<Pick<User, 'role' | 'disabled'>>) =>
    json<User>('PATCH', `/v1/users/${id}`, change),
  invites: () => json<Invite[]>('GET', '/v1/invites'),
  invite: (role: Role, email: string) => json<{ code: string }>('POST', '/v1/invites', { role, email }),
  removeInvite: (code: string) => json<void>('DELETE', `/v1/invites/${code}`),
  shares: (project: string, page: string | null) =>
    json<Share[]>('GET', `/v1/shares?project=${project}${page ? `&page=${page}` : ''}`),
  share: (project: string, page: string | null, edit: boolean, days: number | null) =>
    json<{ token: string }>('POST', '/v1/shares', { project, page, edit, days }),
  removeShare: (token: string) => json<void>('DELETE', `/v1/shares/${token}`),
}
