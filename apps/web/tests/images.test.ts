import { expect, test } from 'bun:test'
import { EditorState, NodeSelection, Selection, TextSelection, type Command } from 'prosemirror-state'
import { enterAfterImage, leftOrRight, upOrDown } from '../src/editor/images'
import { Source } from '../src/editor/markdown'

const start = (text: string, end = false) => {
  const doc = new Source().parse(text)
  return EditorState.create({ doc, selection: end ? Selection.atEnd(doc) : Selection.atStart(doc) })
}
const press = (state: EditorState, command: Command) => {
  let next = state
  const done = command(state, (tr) => (next = state.apply(tr)))
  return done ? next : null
}
/** What is chosen: the address of a picture, or the text of the paragraph with the cursor. */
const at = (state: EditorState | null) => {
  if (!state) return null
  const { selection } = state
  if (selection instanceof NodeSelection) return selection.node.attrs.src ?? selection.node.type.name
  return selection instanceof TextSelection ? selection.$head.parent.textContent : null
}

test('up and down stop at a picture and go on', () => {
  let state = press(start('one\n\n![](/a.png)\n\n![](/b.png)\n\ntwo'), upOrDown(1))!
  expect(at(state)).toBe('/a.png')
  state = press(state, upOrDown(1))!
  expect(at(state)).toBe('/b.png')
  state = press(state, upOrDown(1))!
  expect(at(state)).toBe('two')
  state = press(state, upOrDown(-1))!
  expect(at(state)).toBe('/b.png')
})

test('a picture on its own line of a paragraph', () => {
  const state = press(start('one\n![](/a.png)\ntwo'), upOrDown(1))!
  expect(at(state)).toBe('/a.png')
  expect(press(state, upOrDown(1))!.selection.$head.nodeAfter?.text).toBe('two')
  expect(press(state, upOrDown(-1))!.selection.$head.nodeBefore?.text).toBe('one')
})

test('left and right choose the picture from the edge of the text', () => {
  const one = start('one\n\n![](/a.png)')
  expect(press(one, leftOrRight(1))).toBeNull()
  const end = one.apply(one.tr.setSelection(TextSelection.create(one.doc, 4)))
  expect(at(press(end, leftOrRight(1)))).toBe('/a.png')
  expect(at(press(start('x ![](/a.png)', true), leftOrRight(-1)))).toBe('/a.png')
})

test('a divider after a picture, and the end of the page', () => {
  expect(at(press(press(start('a\n\n![](/a.png)\n\n---\n\nb'), upOrDown(1))!, upOrDown(1)))).toBe('horizontal_rule')
  const last = press(press(start('a\n\n![](/a.png)'), upOrDown(1))!, upOrDown(1))!
  expect(last.selection).toBeInstanceOf(TextSelection)
  expect(last.selection.head).toBe(last.doc.content.size - 1)
})

test('text without pictures is left to the browser', () => {
  expect(press(start('one\n\ntwo'), upOrDown(1))).toBeNull()
  expect(press(start('one\n\ntwo ![](/a.png)'), upOrDown(1))).toBeNull()
})

test('enter on a picture starts a paragraph under it', () => {
  const state = press(press(start('one\n\n![](/a.png)\n\ntwo'), upOrDown(1))!, enterAfterImage)!
  expect(state.doc.childCount).toBe(4)
  expect(state.selection.$head.index(0)).toBe(2)
})
