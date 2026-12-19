import { expect, test } from 'bun:test'
import { Glob } from 'bun'
import { EditorState } from 'prosemirror-state'
import { Source } from '../src/editor/markdown'
import { mapPosition } from '../src/editor/position'

const PAGE = `---
tags: [a]
---
# Title
Straight after the heading
second line with snake_case and https://example.com/a_b_c

* star
* list
    * deep

1) one

| a | b |
|---|---|
| 1 | 2 |

<div align="center">
  <b>html</b>
</div>

- [ ] todo
- [x] done [[Page|label]]

depends on:: [[Postgres]]

[ref]: https://example.com

Setext
======

    indented code


~~~js
const a = "\`\`\`"
~~~`

/** Types at the start of the block that contains `find`. */
function type(source: Source, text: string, find: string, insert: string): string {
  const state = EditorState.create({ doc: source.parse(text) })
  let at = -1
  state.doc.descendants((node, pos) => {
    if (at < 0 && node.isText && node.text!.includes(find)) at = pos + node.text!.indexOf(find)
  })
  return source.serialize(state.apply(state.tr.insertText(insert, at)).doc).text
}

test('opening a page changes nothing', async () => {
  for (const text of ['', '\n', 'a', '\n\n a\n', '\ta\n\n\n\nb  \n', PAGE, PAGE + '\n']) {
    const source = new Source()
    expect(source.serialize(source.parse(text)).text).toBe(text.trim() ? text : '')
  }
  let files = 0
  for await (const path of new Glob('**/*.md').scan({ cwd: 'node_modules', absolute: true, followSymlinks: true })) {
    const text = (await Bun.file(path).text()).replace(/\r\n?/g, '\n')
    const source = new Source()
    if (text.trim() && source.serialize(source.parse(text)).text !== text) throw new Error(path)
    files++
  }
  expect(files).toBeGreaterThan(30)
})

test('editing a block changes only it', () => {
  for (const find of ['Straight', 'star', 'Setext', 'todo', '| a', 'const', 'depends'])
    expect(type(new Source(), PAGE, find, 'X').length).toBeGreaterThan(0)
  expect(type(new Source(), PAGE, 'todo', 'X')).toBe(PAGE.replace('todo', 'Xtodo'))
  expect(type(new Source(), PAGE, '| a', 'X')).toBe(PAGE.replace('| a', 'X| a'))
  expect(type(new Source(), PAGE, 'depends', 'X')).toBe(PAGE.replace('depends', 'Xdepends'))
  // An edited block is separated with a blank line, its text is intact.
  expect(type(new Source(), PAGE, 'Straight', 'X')).toBe(PAGE.replace('\nStraight', '\n\nXStraight'))
})

test('typed text does not turn into markup', () => {
  for (const typed of ['- x ', '# x ', '1. x ', '*x* ', '[x] ', '> x ']) {
    const source = new Source()
    const text = type(source, 'one\nword', 'word', typed)
    const again = new Source().parse(text)
    expect(again.childCount).toBe(1)
    expect(again.textContent).toBe('one' + typed + 'word')
  }
})

test('merging replaces only changed blocks', () => {
  const source = new Source()
  const state = EditorState.create({ doc: source.parse('one\n\ntwo\n\nthree\n') })
  const next = '# new\none\n\ntwo!\n\nthree\n'
  const { from, to, nodes, done } = source.diff(state.doc, next)
  const merged = state.apply(state.tr.replaceWith(from, to, nodes)).doc
  done(merged)
  expect(source.serialize(merged).text).toBe(next)
  expect(merged.lastChild).toBe(state.doc.lastChild)
})

test('emptying and filling a page', () => {
  const source = new Source()
  const doc = source.parse('one\n')
  const state = EditorState.create({ doc })
  const { from, to, nodes, done } = source.diff(doc, '')
  const empty = state.apply(state.tr.replaceWith(from, to, nodes)).doc
  done(empty)
  expect(source.serialize(empty).text).toBe('')
  const filled = source.diff(empty, 'two\n')
  expect([filled.from, filled.to, filled.nodes.length]).toEqual([0, 2, 1])
})

test('the cursor stays in place when others edit', () => {
  // `|` is the cursor.
  const cases = [
    ['one\n\ntwo|', 'one!\n\ntwo|\n\nthree'],
    ['one\n\ntw|o', 'zero\n\none\n\ntw|o'],
    ['one two| three', 'zero one two| three'],
    ['one two| three', 'one two| three four'],
    ['a\n\nb|\n\nc', 'a\n\nc|'],
  ]
  for (const [before, after] of cases) {
    const old = new Source().parse(before!.replace('|', ''))
    const next = new Source().parse(after!.replace('|', ''))
    const position = (doc: typeof old, text: string) => {
      const [left] = text.split('|')
      const block = left!.split('\n\n').length - 1
      let pos = 1 + left!.split('\n\n').at(-1)!.length
      for (let i = 0; i < block; i++) pos += doc.child(i).nodeSize
      return pos
    }
    expect(mapPosition(old, next, position(old, before!))).toBe(position(next, after!))
  }
})
