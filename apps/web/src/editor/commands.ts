import { baseKeymap, chainCommands, exitCode, setBlockType, toggleMark, wrapIn } from 'prosemirror-commands'
import { redo, undo } from 'prosemirror-history'
import {
  InputRule,
  inputRules,
  textblockTypeInputRule,
  undoInputRule,
  wrappingInputRule,
} from 'prosemirror-inputrules'
import type { MarkType, Node, NodeType, ResolvedPos } from 'prosemirror-model'
import { liftListItem, sinkListItem, splitListItem, wrapInList } from 'prosemirror-schema-list'
import { Selection, TextSelection, type Command, type EditorState } from 'prosemirror-state'
import { enterAfterImage, leftOrRight, upOrDown } from './images'
import { schema } from './schema'

const { nodes, marks } = schema as unknown as {
  nodes: Record<string, NodeType>
  marks: Record<string, MarkType>
}

function itemAt($pos: ResolvedPos): { node: Node; pos: number } | null {
  for (let d = $pos.depth; d > 0; d--)
    if ($pos.node(d).type === nodes.list_item) return { node: $pos.node(d), pos: $pos.before(d) }
  return null
}

/** Turns the current block into a list, or a list into another kind of list. */
export function toList(type: 'bullet_list' | 'ordered_list', checked: boolean | null = null): Command {
  return (state, dispatch) => {
    const set = (next: EditorState, send: typeof dispatch) => {
      const item = itemAt(next.selection.$from)
      if (!item) return false
      const list = next.doc.resolve(item.pos)
      const tr = next.tr.setNodeMarkup(item.pos, null, { checked })
      if (list.parent.type !== nodes[type]) tr.setNodeMarkup(list.before(), nodes[type])
      send?.(tr)
      return true
    }
    if (itemAt(state.selection.$from)) return set(state, dispatch)
    return wrapInList(nodes[type]!)(
      state,
      dispatch &&
        ((tr) => {
          // One step for undo.
          const item = itemAt(tr.selection.$from)
          if (item && checked !== null) tr.setNodeMarkup(item.pos, null, { checked })
          dispatch(tr)
        }),
    )
  }
}

export const toParagraph: Command = (state, dispatch, view) =>
  (itemAt(state.selection.$from) ? liftListItem(nodes.list_item!) : setBlockType(nodes.paragraph!))(
    state,
    dispatch,
    view,
  )
export const toHeading = (level: number) => setBlockType(nodes.heading!, { level })
export const toCode = setBlockType(nodes.code_block!)
export const toQuote = wrapIn(nodes.blockquote!)

/** Replaces an empty paragraph with the node, or puts it after the current block. */
export function insertBlock(node: Node, cursorInside = false): Command {
  return (state, dispatch) => {
    const { $from } = state.selection
    const empty = $from.parent.type === nodes.paragraph && !$from.parent.content.size
    const at = $from.depth ? (empty ? $from.before() : $from.after()) : $from.pos
    const tr = state.tr
    if (empty) tr.delete(at, $from.after())
    tr.insert(at, node)
    const after = at + node.nodeSize
    if (cursorInside) tr.setSelection(Selection.near(tr.doc.resolve(at + 1)))
    else {
      if (after >= tr.doc.content.size) tr.insert(after, nodes.paragraph!.create())
      tr.setSelection(Selection.near(tr.doc.resolve(after)))
    }
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

export const insertDivider = insertBlock(nodes.horizontal_rule!.create())
export const insertTable = insertBlock(
  nodes.raw!.create(null, schema.text('|   |   |\n| --- | --- |\n|   |   |')),
  true,
)

/** Swaps the top-level block with its neighbor. */
function moveBlock(direction: -1 | 1): Command {
  return (state, dispatch) => {
    const { $from, anchor, head } = state.selection
    const index = $from.index(0)
    const other = index + direction
    if (!$from.depth || other < 0 || other >= state.doc.childCount) return false
    const node = state.doc.child(index)
    const start = $from.before(1)
    const size = state.doc.child(other).nodeSize
    const target = direction < 0 ? start - size : start + size
    const tr = state.tr.delete(start, start + node.nodeSize).insert(target, node)
    const shift = target - start
    if (state.selection instanceof TextSelection && state.selection.$to.index(0) === index)
      tr.setSelection(TextSelection.create(tr.doc, anchor + shift, head + shift))
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

const enterInList: Command = (state, dispatch) => {
  const item = itemAt(state.selection.$from)
  const checked = item?.node.attrs.checked === undefined || item.node.attrs.checked === null ? null : false
  return splitListItem(nodes.list_item!, { checked })(state, dispatch)
}

const lineBreak: Command = (state, dispatch) => {
  if (!state.selection.$from.parent.type.validContent(state.selection.$from.parent.content)) return false
  dispatch?.(state.tr.replaceSelectionWith(nodes.hard_break!.create()).scrollIntoView())
  return true
}

/** Enter after ```js, for which there is no rule: rules see only characters. */
const enterAfterFence: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  const params = /^```([\w+#-]*)$/.exec($from.parent.textContent)?.[1]
  if (!empty || $from.parent.type !== nodes.paragraph || params === undefined || $from.parentOffset < $from.parent.content.size) return false
  const tr = state.tr.delete($from.start(), $from.end())
  if (!tr.doc.resolve(tr.mapping.map($from.before())).parent.canReplaceWith($from.index(-1), $from.indexAfter(-1), nodes.code_block!)) return false
  dispatch?.(tr.setBlockType($from.start(), $from.start(), nodes.code_block!, { params }))
  return true
}

const codeNewLine: Command = (state, dispatch) => {
  if (state.selection.$from.parent.type !== nodes.raw) return false
  dispatch?.(state.tr.insertText('\n').scrollIntoView())
  return true
}

const codeTab: Command = (state, dispatch) => {
  if (!state.selection.$from.parent.type.spec.code) return false
  dispatch?.(state.tr.insertText('  '))
  return true
}

/** Backspace at the start of a heading or code makes it a paragraph. */
const clearBlock: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  if (!empty || $from.parentOffset || $from.parent.type === nodes.paragraph || !$from.depth) return false
  return setBlockType(nodes.paragraph!)(state, dispatch)
}

export const keys: Record<string, Command> = {
  ...baseKeymap,
  'Mod-z': undo,
  'Mod-Shift-z': redo,
  'Mod-y': redo,
  'Mod-b': toggleMark(marks.strong!),
  'Mod-i': toggleMark(marks.em!),
  'Mod-e': toggleMark(marks.code!),
  'Mod-Shift-x': toggleMark(marks.strike!),
  'Mod-Alt-0': toParagraph,
  'Mod-Alt-1': toHeading(1),
  'Mod-Alt-2': toHeading(2),
  'Mod-Alt-3': toHeading(3),
  'Shift-Enter': chainCommands(exitCode, lineBreak),
  Enter: chainCommands(enterAfterImage, enterAfterFence, enterInList, codeNewLine, baseKeymap.Enter!),
  Tab: chainCommands(codeTab, sinkListItem(nodes.list_item!)),
  'Shift-Tab': liftListItem(nodes.list_item!),
  ArrowUp: upOrDown(-1),
  ArrowDown: upOrDown(1),
  ArrowLeft: leftOrRight(-1),
  ArrowRight: leftOrRight(1),
  'Alt-ArrowUp': moveBlock(-1),
  'Alt-ArrowDown': moveBlock(1),
  Backspace: chainCommands(undoInputRule, clearBlock, baseKeymap.Backspace!),
}

function markRule(pattern: RegExp, mark: MarkType): InputRule {
  return new InputRule(pattern, (state, match, start, end) => {
    const text = match.at(-1)!
    const from = start + match[0].length - match[0].trimStart().length
    if (state.doc.rangeHasMark(from, end, marks.code!)) return null
    return state.tr.replaceWith(from, end, schema.text(text, [mark.create()])).removeStoredMark(mark)
  })
}

export const rules = inputRules({
  rules: [
    textblockTypeInputRule(/^(#{1,6})\s$/, nodes.heading!, (m) => ({ level: m[1]!.length })),
    textblockTypeInputRule(/^```([\w+#-]*)\s$/, nodes.code_block!, (m) => ({ params: m[1] })),
    wrappingInputRule(/^\s*>\s$/, nodes.blockquote!),
    wrappingInputRule(/^\s*[-*+]\s$/, nodes.bullet_list!),
    wrappingInputRule(
      /^(\d+)[.)]\s$/,
      nodes.ordered_list!,
      (m) => ({ order: Number(m[1]) }),
      (m, node) => node.childCount + node.attrs.order === Number(m[1]),
    ),
    new InputRule(/^\[([ xX]?)\]\s$/, (state, match, start, end) => {
      const checked = /x/i.test(match[1]!)
      const cleared = state.apply(state.tr.delete(start, end))
      let result = null
      toList('bullet_list', checked)(cleared, (tr) => {
        // The same steps on top of the deletion, as one change.
        result = state.tr.delete(start, end)
        for (const step of tr.steps) result.step(step)
      })
      return result
    }),
    new InputRule(/^(---|\*\*\*)$/, (state, _, start) => {
      const tr = state.tr.delete(start - 1, state.selection.$from.after())
      tr.insert(start - 1, [nodes.horizontal_rule!.create(), nodes.paragraph!.create()])
      return tr.setSelection(Selection.near(tr.doc.resolve(start)))
    }),
    new InputRule(/\[\[([^[\]\n]+)\]\]$/, (state, match, start, end) =>
      state.tr.replaceWith(start, end, nodes.page_link!.create({ target: match[1] })),
    ),
    markRule(/(?:^|\s)\*\*([^*\s](?:[^*]*[^*\s])?)\*\*$/, marks.strong!),
    markRule(/(?:^|\s)\*([^*\s](?:[^*]*[^*\s])?)\*$/, marks.em!),
    markRule(/(?:^|\s)~~([^~\s](?:[^~]*[^~\s])?)~~$/, marks.strike!),
    markRule(/(?:^|\s)`([^`]+)`$/, marks.code!),
  ],
})
