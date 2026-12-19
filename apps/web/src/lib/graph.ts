// Pages and links between them as a graph.
import type { SimulationLinkDatum, SimulationNodeDatum } from 'd3-force'
import type { Arrow, PageTitle } from './api'

export interface Dot extends SimulationNodeDatum {
  id: string
  title: string
  /** Links mention it, but there is no such page. */
  missing: boolean
  /** The title is a tag with `#`. */
  tag: boolean
  links: number
}
export interface Line extends SimulationLinkDatum<Dot> {
  source: Dot
  target: Dot
  relation: string
}

interface Wanted {
  /** Pages without links. */
  alone: boolean
  missing: boolean
  tags?: boolean
  /** Only this page and what is this many steps away from it. */
  around?: { id: string; steps: number } | null
}

/** Dots that were there before are kept, so they stay where they are. */
export function graphOf(pages: PageTitle[], arrows: Arrow[], wanted: Wanted, before: Dot[] = []): { dots: Dot[]; lines: Line[] } {
  const old = new Map(before.map((dot) => [dot.id, dot]))
  const dots = new Map<string, Dot>()
  const add = (id: string, title: string, missing: boolean, tag = false) =>
    dots.set(id, Object.assign(old.get(id) ?? ({} as Dot), { id, title, missing, tag, links: 0 }))
  for (const page of pages) add(page.id, page.title, false)

  // Several links between two pages are one line; a named relation is worth more than a plain link.
  const lines = new Map<string, Line>()
  for (const arrow of arrows) {
    const to = arrow.to ?? `?${arrow.title.trim().toLowerCase()}`
    if (!dots.has(to)) {
      if (arrow.to !== null || !wanted.missing) continue
      add(to, arrow.title, true)
    }
    const [source, target] = [dots.get(arrow.from), dots.get(to)!]
    if (!source) continue
    const name = `${arrow.from} ${to}`
    const known = lines.get(name)
    if (!known) lines.set(name, { source, target, relation: arrow.relation })
    else if (arrow.relation) known.relation = [known.relation, arrow.relation].filter(Boolean).join(', ')
  }

  if (wanted.tags)
    for (const page of pages)
      for (const tag of page.tags ?? []) {
        const id = `#${tag.toLowerCase()}`
        if (!dots.has(id)) add(id, `#${tag}`, false, true)
        lines.set(`${page.id} ${id}`, { source: dots.get(page.id)!, target: dots.get(id)!, relation: '' })
      }

  let shown = [...lines.values()]
  let left = [...dots.values()]
  if (wanted.around) {
    const near = new Set([wanted.around.id])
    for (let step = 0; step < wanted.around.steps; step++)
      for (const id of [...near])
        for (const { source, target } of shown) {
          if (source.id === id) near.add(target.id)
          if (target.id === id) near.add(source.id)
        }
    left = left.filter((dot) => near.has(dot.id))
    shown = shown.filter((line) => near.has(line.source.id) && near.has(line.target.id))
  }
  for (const { source, target } of shown) {
    source.links++
    target.links++
  }
  if (!wanted.alone && !wanted.around) left = left.filter((dot) => dot.links)
  return { dots: left, lines: shown }
}

export const radius = (dot: Dot) => 3.5 + Math.sqrt(dot.links) * 1.8
