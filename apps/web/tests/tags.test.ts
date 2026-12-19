import { expect, test } from 'bun:test'
import { Source } from '../src/editor/markdown'
import { schema } from '../src/editor/schema'
import { graphOf } from '../src/lib/graph'
import { hasTag, isTag, matching, TAG, tagsOf } from '../src/lib/tags'

const page = (id: string, ...tags: string[]) => ({ id, title: id, folder: '', tags })
const pages = [page('a', 'Work/plans'), page('b', 'work/ideas', 'home'), { id: 'c', title: 'c', folder: '' }]

test('a tag counts for the ones above it', () => {
  expect(tagsOf(pages)).toEqual([
    { name: 'home', pages: 1 },
    { name: 'Work', pages: 2 },
    { name: 'work/ideas', pages: 1 },
    { name: 'Work/plans', pages: 1 },
  ])
  expect(pages.filter((one) => hasTag(one, 'WORK')).length).toBe(2)
  expect(hasTag(page('x', 'workshop'), 'work')).toBe(false)
  expect(matching(tagsOf(pages), 'pl').map((tag) => tag.name)).toEqual(['Work/plans'])
})

test('what is typed is a tag by the same rules as on the server', () => {
  const found = [...'#План x#no #1 #a//b (#c) #мой_тег, #tail/'.matchAll(TAG)].map((m) => m[1]!.replace(/[/-]+$/, '')).filter(isTag)
  expect(found).toEqual(['План', 'мой_тег', 'tail'])
})

test('tags are written without escapes', () => {
  const write = (text: string) =>
    new Source().serialize(schema.nodes.doc!.create(null, schema.nodes.paragraph!.create(null, schema.text(text)))).text.trim()
  expect(write('#мой_тег a_б_ *x* #a_b')).toBe('#мой_тег a\\_б\\_ \\*x\\* #a_b')
  expect(write('# not a heading')).toBe('\\# not a heading')
})

test('tags can be dots of the graph', () => {
  const graph = graphOf(pages, [], { alone: false, missing: true, tags: true })
  expect(graph.dots.map((dot) => dot.id)).toEqual(['a', 'b', '#work/plans', '#work/ideas', '#home'])
  expect(graph.lines.length).toBe(3)
})
