import type { PageTitle } from './api'

export type Row =
  | { kind: 'folder'; path: string; name: string; depth: number; open: boolean }
  | { kind: 'page'; page: PageTitle; depth: number }

export const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)
export const parentOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))
export const inside = (parent: string, name: string) => (parent ? `${parent}/${name}` : name)

/** The folder and the ones above it, from the top. */
export const chain = (path: string): string[] =>
  path ? path.split('/').map((_, i, names) => names.slice(0, i + 1).join('/')) : []

const byName = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true })

/** What the list shows: folders first, then pages; the inside of a closed folder is left out. */
export function rows(folders: string[], pages: PageTitle[], open: ReadonlySet<string>): Row[] {
  const subfolders = Map.groupBy(folders, parentOf)
  const contents = Map.groupBy(pages, (page) => page.folder)
  const walk = (parent: string, depth: number): Row[] => [
    ...(subfolders.get(parent) ?? [])
      .toSorted((a, b) => byName(nameOf(a), nameOf(b)))
      .flatMap((path): Row[] => {
        const shown = open.has(path)
        return [{ kind: 'folder', path, name: nameOf(path), depth, open: shown }, ...(shown ? walk(path, depth + 1) : [])]
      }),
    ...(contents.get(parent) ?? [])
      .toSorted((a, b) => byName(a.title, b.title))
      .map((page): Row => ({ kind: 'page', page, depth })),
  ]
  return walk('', 0)
}
