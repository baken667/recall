// Tags of pages. The rules of what is a tag are in crates/core/src/tags.rs.
import type { PageTitle } from './api'

export interface Tag {
  name: string
  pages: number
}

/** The same as `name` in crates/core/src/tags.rs, for what is being typed. */
export const TAG = /(?<=^|\s)#([\p{Alphabetic}\p{N}_/-]+)/gu
export const isTag = (name: string) => /\p{Alphabetic}/u.test(name) && !/^\/|\/\/|[/-]$/.test(name) && name.length <= 100

const key = (tag: string) => tag.toLowerCase()

/** `work` is also on pages with `work/plans`. */
export function hasTag(page: PageTitle, tag: string): boolean {
  const wanted = key(tag)
  return (page.tags ?? []).some((own) => key(own) === wanted || key(own).startsWith(`${wanted}/`))
}

/** Every tag and everything above it, by name. Case does not matter, the first spelling is shown. */
export function tagsOf(pages: PageTitle[]): Tag[] {
  const found = new Map<string, Tag>()
  for (const page of pages) {
    const own = new Map<string, string>()
    for (const tag of page.tags ?? []) {
      const parts = tag.split('/')
      parts.forEach((_, i) => {
        const name = parts.slice(0, i + 1).join('/')
        if (!own.has(key(name))) own.set(key(name), name)
      })
    }
    for (const [id, name] of own) {
      const known = found.get(id)
      if (known) known.pages++
      else found.set(id, { name, pages: 1 })
    }
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }))
}

/** The ones that begin with what is typed go first. */
export function matching(tags: Tag[], query: string): Tag[] {
  const wanted = key(query)
  const rank = (tag: Tag) => (key(tag.name).startsWith(wanted) ? 0 : 1)
  return tags.filter((tag) => key(tag.name).includes(wanted)).sort((a, b) => rank(a) - rank(b) || b.pages - a.pages)
}
