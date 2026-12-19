// Pictures: their size, and arrow keys around them. A picture is a letter in a line, so without this the cursor goes past
// one that stands on its own line.
import type { Node } from 'prosemirror-model'
import { NodeSelection, Selection, TextSelection, type Command, type EditorState } from 'prosemirror-state'
import type { EditorView } from 'prosemirror-view'
import { schema } from './schema'

const { image, hard_break, paragraph } = schema.nodes

/** Widths in pixels; `null` is as large as fits. */
export const sizes = [
  { key: 'sizeSmall', width: 240 },
  { key: 'sizeMedium', width: 420 },
  { key: 'sizeFull', width: null },
] as const

/** The width is written like in Obsidian: `![alt|300](…)`. */
export function sizeOf(node: Node): { alt: string; width: number | null } {
  const [, alt, width] = /^(.*?)\|(\d{1,4})(?:x\d+)?$/s.exec(node.attrs.alt ?? '') ?? []
  return width ? { alt: alt!, width: Number(width) } : { alt: node.attrs.alt ?? '', width: null }
}
export const withSize = (alt: string, width: number | null) => (width ? `${alt}|${width}` : alt || null)

type Direction = -1 | 1
interface Line {
  from: number
  to: number
  /** The pictures, if there is nothing else in the line. */
  images: number[]
}

/** The part of a paragraph between line breaks. */
function lineAt(doc: Node, pos: number): Line | null {
  const $pos = doc.resolve(pos)
  if (!$pos.parent.inlineContent) return null
  const start = $pos.start()
  let line: Line = { from: start, to: start, images: [] }
  let text = false
  let done = false
  $pos.parent.forEach((node, offset) => {
    if (done) return
    const at = start + offset
    if (node.type === hard_break) {
      if (pos <= at) done = true
      else {
        line = { from: at + 1, to: at + 1, images: [] }
        text = false
      }
      return
    }
    line.to = at + node.nodeSize
    if (node.type === image) line.images.push(at)
    else if (!node.isText || node.text!.trim()) text = true
  })
  return text ? { ...line, images: [] } : line
}

/** The line after this one or before it. A selection if there is no text there, such as a divider. */
function nextLine(doc: Node, line: Line, direction: Direction): Line | Selection | null {
  const $edge = doc.resolve(direction > 0 ? line.to : line.from)
  if ($edge.pos !== (direction > 0 ? $edge.end() : $edge.start())) return lineAt(doc, $edge.pos + direction)
  if (!$edge.depth) return null
  const next = Selection.findFrom(doc.resolve(direction > 0 ? $edge.after() : $edge.before()), direction)
  return next instanceof TextSelection ? lineAt(doc, next.head) : next
}

const chosenImage = ({ selection }: EditorState) =>
  selection instanceof NodeSelection && selection.node.type === image ? selection : null

/** Where the cursor lands in the line when it comes from a picture: at the left, like the picture. */
function landing(view: EditorView | undefined, line: Line, direction: Direction): number {
  const edge = direction > 0 ? line.from : line.to
  if (!view) return edge
  const row = view.coordsAtPos(edge)
  const { left } = view.coordsAtPos(view.state.selection.from)
  const found = view.posAtCoords({ left: left + 1, top: (row.top + row.bottom) / 2 })?.pos
  return found !== undefined && found >= line.from && found <= line.to ? found : edge
}

export const upOrDown =
  (direction: Direction): Command =>
  (state, dispatch, view) => {
    const { doc, selection } = state
    const chosen = chosenImage(state)
    if (!chosen && !(selection instanceof TextSelection && selection.empty)) return false
    const line = lineAt(doc, selection.from)
    if (!line) return false
    const go = (to: Selection) => (dispatch?.(state.tr.setSelection(to).scrollIntoView()), true)

    if (!chosen && view) {
      // A long line takes several rows: the cursor has to be in the last one.
      const [cursor, edge] = [selection.head, direction > 0 ? line.to : line.from].map((pos) => view.coordsAtPos(pos))
      if (direction > 0 ? edge!.top >= cursor!.bottom : edge!.bottom <= cursor!.top) return false
    }
    const next = nextLine(doc, line, direction)
    if (next && !(next instanceof Selection) && next.images.length) return go(NodeSelection.create(doc, next.images[0]!))
    if (!chosen) return false
    // Among words the browser knows better where the next row is.
    if (!line.images.length) {
      dispatch?.(state.tr.setSelection(TextSelection.create(doc, direction > 0 ? selection.to : selection.from)))
      return false
    }
    if (next instanceof Selection) return go(next)
    if (!next) return go(TextSelection.create(doc, direction > 0 ? line.to : line.from))
    return go(TextSelection.create(doc, landing(view, next, direction)))
  }

/** At the edge of a line the next thing is the picture itself and not a place next to it. */
export const leftOrRight =
  (direction: Direction): Command =>
  (state, dispatch) => {
    const { doc, selection } = state
    if (!(selection instanceof TextSelection) || !selection.empty) return false
    const { $head, head } = selection
    const select = (pos: number) => (dispatch?.(state.tr.setSelection(NodeSelection.create(doc, pos)).scrollIntoView()), true)

    const beside = $head.textOffset ? null : direction > 0 ? $head.nodeAfter : $head.nodeBefore
    if (beside?.type === image) return select(direction > 0 ? head : head - 1)
    const line = lineAt(doc, head)
    if (!line || head !== (direction > 0 ? line.to : line.from)) return false
    const next = nextLine(doc, line, direction)
    if (!next || next instanceof Selection || !next.images.length) return false
    return select(direction > 0 ? next.images[0]! : next.images.at(-1)!)
  }

/** Enter on a picture starts a paragraph under it. */
export const enterAfterImage: Command = (state, dispatch) => {
  const chosen = chosenImage(state)
  if (!chosen || chosen.$to.parent.type !== paragraph || chosen.to !== chosen.$to.end()) return false
  const tr = state.tr.split(chosen.to)
  dispatch?.(tr.setSelection(TextSelection.create(tr.doc, chosen.to + 2)).scrollIntoView())
  return true
}
