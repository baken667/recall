// Markdown files in and out. Only names and text here; what is uploaded is decided by the caller.
import { strToU8, unzipSync, zipSync } from 'fflate'

export interface Entry {
  path: string
  data: Uint8Array
}
export interface ImportedPage {
  path: string
  title: string
  folder: string
}

const MARKDOWN = /\.(md|markdown)$/i
const PICTURE = /\.(png|jpe?g|gif|webp|avif)$/i
export const isMarkdown = (path: string) => MARKDOWN.test(path)
export const isPicture = (path: string) => PICTURE.test(path)

/** The same limits as on the server. */
const MAX_TEXT = 8 * 1024 * 1024
const MAX_PICTURE = 20 * 1024 * 1024

/** Files as they were chosen, with the insides of zip archives. */
export async function entries(files: File[]): Promise<Entry[]> {
  const found: Entry[] = []
  for (const file of files) {
    const data = new Uint8Array(await file.arrayBuffer())
    if (!/\.zip$/i.test(file.name)) {
      found.push({ path: file.name, data })
      continue
    }
    const inside = unzipSync(data, {
      filter: ({ name, originalSize }) =>
        !/(^|\/)(\.|__MACOSX\/)/.test(name) &&
        ((isMarkdown(name) && originalSize <= MAX_TEXT) || (isPicture(name) && originalSize <= MAX_PICTURE)),
    })
    for (const [path, data] of Object.entries(inside)) found.push({ path, data })
  }
  return found
}

const base = (path: string) => path.slice(path.lastIndexOf('/') + 1)
const above = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))

/** An archive of a whole project starts with the file that describes it. */
export async function isRecallArchive(file: Blob): Promise<boolean> {
  return (await file.slice(30, 41).text()) === 'recall.json'
}

/** An archive of a folder often has everything inside that folder. Its name is the name of the project. */
export function withoutRoot(found: Entry[]): { name: string; found: Entry[] } {
  const root = found[0]?.path.split('/')[0] ?? ''
  if (!root || !found.every(({ path }) => path.startsWith(`${root}/`))) return { name: '', found }
  return { name: root, found: found.map(({ path, data }) => ({ path: path.slice(root.length + 1), data })) }
}

/** Pages are named after files. The folder is added only if names repeat, like in `recall import`. */
export function pagesOf(paths: string[]): ImportedPage[] {
  const taken = new Set<string>()
  return paths
    .filter(isMarkdown)
    .sort()
    .map((path) => {
      const whole = path.replace(MARKDOWN, '')
      // These would break links to the page.
      const clean = (name: string) => name.replace(/[[\]|#\p{Cc}\s]+/gu, ' ').trim().slice(0, 200).trim() || 'Untitled'
      let title = clean(base(whole))
      if (taken.has(title.toLowerCase())) title = clean(whole)
      for (let n = 2; taken.has(title.toLowerCase()); n++) title = `${clean(base(whole)).slice(0, 190)} ${n}`
      taken.add(title.toLowerCase())
      return { path, title, folder: above(path) }
    })
}

/** The path a link in the file `from` leads to. `null` if it leads out of the files. */
function resolve(from: string, link: string): string | null {
  if (/^([a-z][\w+.-]*:|[/#])/i.test(link)) return null
  let path = link.replace(/[?#].*$/, '')
  try {
    path = decodeURIComponent(path)
  } catch {
    // A name with a lone `%`.
  }
  const parts = above(from).split('/').filter(Boolean)
  for (const part of path.split('/')) {
    if (part === '..') parts.pop()
    else if (part && part !== '.') parts.push(part)
  }
  return parts.join('/')
}

const LINK = /(!?)\[([^\]\n]*)\]\(\s*<?([^()<>\n]+?)>?(\s+"[^"\n]*")?\s*\)/g
/** Obsidian: `![[picture.png|300]]`. */
const EMBED = /!\[\[([^[\]|\n]+)(?:\|([^[\]\n]*))?\]\]/g

const picturePath = (from: string, link: string, paths: string[]) => {
  const exact = resolve(from, link.trim())
  if (exact === null || !isPicture(exact)) return null
  // Obsidian looks for a picture by its name alone.
  return paths.find((path) => path === exact) ?? paths.find((path) => base(path) === base(exact)) ?? null
}

/** Pictures among `paths` that the text shows. */
export function picturesIn(text: string, from: string, paths: string[]): string[] {
  const links = [...[...text.matchAll(LINK)].filter((m) => m[1]).map((m) => m[3]!), ...[...text.matchAll(EMBED)].map((m) => m[1]!)]
  return [...new Set(links.flatMap((link) => picturePath(from, link, paths) ?? []))]
}

/** Points links at uploaded pictures and at the pages the neighboring files became. */
export function relink(text: string, from: string, pictures: Map<string, string>, pages: ImportedPage[]): string {
  const paths = [...pictures.keys()]
  return text
    .replace(LINK, (whole, sign: string, label: string, link: string, title = '') => {
      if (sign) {
        const path = picturePath(from, link, paths)
        return path ? `![${label}](${pictures.get(path)}${title})` : whole
      }
      const path = resolve(from, link)
      const page = path && pages.find((page) => page.path === path)
      if (!page) return whole
      return label && label !== page.title ? `[[${page.title}|${label}]]` : `[[${page.title}]]`
    })
    .replace(EMBED, (whole, link: string, size?: string) => {
      const path = picturePath(from, link, paths)
      if (!path) return whole
      return `![${base(path).replace(PICTURE, '')}${size ? `|${size}` : ''}](${pictures.get(path)})`
    })
}

/** Requests of a reasonable size. */
export function inBatches<T extends { text: string }>(pages: T[], limit = 1024 * 1024): T[][] {
  const batches: T[][] = []
  let size = Infinity
  for (const page of pages) {
    size += page.text.length
    if (size > limit) {
      batches.push([])
      size = page.text.length
    }
    batches.at(-1)!.push(page)
  }
  return batches
}

const UPLOADED = /(\]\(\s*<?)\/(files\/[\w-]+\.\w+)/g

/** Addresses of pictures kept on the server. */
export const uploaded = (text: string) => [...new Set([...text.matchAll(UPLOADED)].map((m) => m[2]!))]

interface Packed {
  name: string
  data: Uint8Array
  type: string
}

/** One file. Pictures are reached by their addresses. */
export const markdownFile = (name: string, text: string, address: (src: string) => string): Packed => ({
  name: `${name}.md`,
  data: strToU8(text.replace(UPLOADED, (_, before: string, path: string) => before + address(`/${path}`))),
  type: 'text/markdown',
})

/** The page with its pictures. */
export function pack(name: string, text: string, pictures: Map<string, Uint8Array>): Packed {
  if (!pictures.size) return { name: `${name}.md`, data: strToU8(text), type: 'text/markdown' }
  const near = text.replace(UPLOADED, (whole, before: string, path: string) => (pictures.has(path) ? before + path : whole))
  const files = { [`${name}.md`]: strToU8(near), ...Object.fromEntries(pictures) }
  // Pictures are compressed already.
  return { name: `${name}.zip`, data: zipSync(files, { level: 0 }), type: 'application/zip' }
}

export function fileName(title: string): string {
  const name = title.replace(/[/\\:*?"<>|\p{Cc}]/gu, '-').replace(/^\.+/, '').slice(0, 80).trim()
  return name || 'page'
}
