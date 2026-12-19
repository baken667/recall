import { expect, test } from 'bun:test'
import { graphOf } from '../src/lib/graph'

const pages = ['a', 'b', 'c', 'd', 'e'].map((id) => ({ id, title: id.toUpperCase(), folder: '' }))
const arrow = (from: string, to: string | null, relation = '', title = 'X') => ({ from, to, relation, title })
const arrows = [arrow('a', 'b'), arrow('a', 'b', 'uses'), arrow('b', 'c'), arrow('c', 'd'), arrow('a', null), arrow('b', null, '', ' x ')]
const ids = (graph: ReturnType<typeof graphOf>) => graph.dots.map((dot) => dot.id)

test('links become lines, and missing pages are dots too', () => {
  const graph = graphOf(pages, arrows, { alone: true, missing: true })
  expect(ids(graph)).toEqual(['a', 'b', 'c', 'd', 'e', '?x'])
  expect(graph.lines.map((line) => [line.source.id, line.target.id, line.relation])).toEqual([
    ['a', 'b', 'uses'],
    ['b', 'c', ''],
    ['c', 'd', ''],
    ['a', '?x', ''],
    ['b', '?x', ''],
  ])
  expect(ids(graphOf(pages, arrows, { alone: false, missing: false }))).toEqual(['a', 'b', 'c', 'd'])
})

test('only what is near one page', () => {
  expect(ids(graphOf(pages, arrows, { alone: true, missing: false, around: { id: 'a', steps: 2 } }))).toEqual(['a', 'b', 'c'])
  expect(ids(graphOf(pages, arrows, { alone: false, missing: true, around: { id: 'e', steps: 2 } }))).toEqual(['e'])
})

test('dots stay where they were', () => {
  const first = graphOf(pages, arrows, { alone: true, missing: true })
  first.dots[0]!.x = 42
  expect(graphOf(pages, [], { alone: true, missing: true }, first.dots).dots[0]).toMatchObject({ id: 'a', x: 42, links: 0 })
})
