import 'prosemirror-view/style/prosemirror.css'
import 'prosemirror-gapcursor/style/gapcursor.css'
import { dropCursor } from 'prosemirror-dropcursor'
import { gapCursor } from 'prosemirror-gapcursor'
import { history } from 'prosemirror-history'
import { keymap } from 'prosemirror-keymap'
import { Slice, type Node } from 'prosemirror-model'
import { EditorState, NodeSelection, Plugin, Selection, TextSelection, type Command, type Transaction } from 'prosemirror-state'
import { Decoration, DecorationSet, EditorView, type NodeView, type ViewMutationRecord } from 'prosemirror-view'
import { block_starts } from '../wasm/recall_wasm'
import { CodeView, codeColors } from './code'
import { keys, rules } from './commands'
import { sizeOf, withSize } from './images'
import { mapPosition } from './position'
import { Source, tableHtml, toMarkdown } from './markdown'
import { isTag, TAG } from '../lib/tags'
import { linkLabel, safeHref, schema } from './schema'

/** What the person is typing after `/`, `[[` or `#`. */
export interface Suggest {
  kind: 'slash' | 'page' | 'tag'
  query: string
  from: number
  to: number
}

/** What a menu was opened on. */
export type Target =
  | { kind: 'image'; pos: number; node: Node }
  | { kind: 'link'; href: string; from: number; to: number }
  | { kind: 'page'; name: string; pos: number; node: Node }

export interface Options {
  editable: boolean
  placeholder: string
  /** Turns the address in the text into one the browser can load. */
  fileUrl: (src: string) => string
  onChange: () => void
  /** After every change of the text or the selection. */
  onUpdate: () => void
  onSuggestKey: (event: KeyboardEvent) => boolean
  openPage: (target: string) => void
  openTag: (name: string) => void
  copy: (text: string) => void
  uploadImage: (file: File) => Promise<string | null>
}

const isImage = (file: File) => file.type.startsWith('image/')

export class Editor {
  readonly view: EditorView
  private source = new Source()
  private dismissed: number | null = null

  constructor(
    place: HTMLElement,
    text: string,
    private options: Options,
  ) {
    const state = EditorState.create({
      doc: this.source.parse(text),
      plugins: [rules, keymap(keys), history(), dropCursor({ color: 'var(--link)', width: 2 }), gapCursor(), this.hints(), tagMarks, codeColors],
    })
    this.view = new EditorView(place, {
      state,
      editable: () => options.editable,
      dispatchTransaction: (tr) => this.dispatch(tr),
      attributes: { class: 'prose', role: 'textbox', 'aria-multiline': 'true' },
      nodeViews: {
        image: (node) => image(node, options.fileUrl),
        list_item: (node, view, getPos) => new ItemView(node, view, getPos),
        code_block: (node, view, getPos) => new CodeView(node, view, getPos, options.copy),
        raw: (node, view, getPos) => new RawView(node, view, getPos),
      },
      handleKeyDown: (_, event) => options.onSuggestKey(event),
      handleDOMEvents: {
        click: (_, event) => this.click(event),
        // Opening a link must not move the cursor first.
        mousedown: (_, event) => !!(event.target as Element).closest?.('a, [data-tag]') && (event.preventDefault(), true),
      },
      handlePaste: (_, event) => this.takeImages(event.clipboardData),
      handleDrop: (view, event, _slice, moved) => {
        if (moved) return false
        const at = view.posAtCoords({ left: event.clientX, top: event.clientY })
        if (at && event.dataTransfer?.files.length)
          view.dispatch(view.state.tr.setSelection(Selection.near(view.state.doc.resolve(at.pos))))
        return this.takeImages(event.dataTransfer)
      },
      clipboardTextParser: (text) => Slice.maxOpen(new Source().parse(text.replace(/\r\n?/g, '\n')).content),
      clipboardTextSerializer: (slice) => {
        const first = slice.content.firstChild
        if (slice.content.childCount === 1 && first?.isTextblock && slice.openStart)
          return first.type.spec.code ? first.textContent : toMarkdown(schema.nodes.doc!.create(null, schema.nodes.paragraph!.create(null, first.content)))
        return toMarkdown(schema.nodes.doc!.create(null, slice.content))
      },
    })
  }

  get text(): string {
    return this.source.serialize(this.view.state.doc).text
  }

  destroy() {
    this.view.destroy()
  }

  private dispatch(tr: Transaction) {
    this.view.updateState(this.view.state.apply(tr))
    if (tr.docChanged && !tr.getMeta('remote')) this.options.onChange()
    this.options.onUpdate()
  }

  /** Shows the text changed elsewhere, keeping the cursor where it was. */
  replace(text: string) {
    const { state } = this.view
    const { from, to, nodes, done } = this.source.diff(state.doc, text)
    const tr = state.tr
    if (from !== to || nodes.length) tr.replaceWith(from, to, nodes)
    if (tr.docChanged) {
      const { anchor, head } = state.selection
      const $head = tr.doc.resolve(mapPosition(state.doc, tr.doc, head))
      const $anchor = tr.doc.resolve(mapPosition(state.doc, tr.doc, anchor))
      const range = anchor !== head && $anchor.parent.inlineContent && $head.parent.inlineContent
      tr.setSelection(range ? TextSelection.between($anchor, $head) : Selection.near($head))
      this.view.dispatch(tr.setMeta('remote', true).setMeta('addToHistory', false))
    }
    done(this.view.state.doc)
  }

  run(command: Command) {
    command(this.view.state, this.view.dispatch, this.view)
    this.view.focus()
  }

  /** The unfinished `/command`, `[[link` or `#tag` before the cursor. */
  suggest(): Suggest | null {
    const { $from, empty } = this.view.state.selection
    if (!empty || !this.options.editable || !$from.parent.inlineContent || $from.parent.type.spec.code) return null
    const before = $from.parent.textBetween(0, $from.parentOffset, undefined, '\ufffc')
    const page = /\[\[([^[\]\n\ufffc]*)$/.exec(before)
    const slash = /(?:^|\s)\/([\p{L}\d]*)$/u.exec(before)
    // A lone `#` at the start is a heading to be.
    const tag = /(?:\s#|^#(?=.))([\p{Alphabetic}\p{N}_/-]*)$/u.exec(before)
    const match = page ?? slash ?? tag
    if (!match) {
      this.dismissed = null
      return null
    }
    const kind = page ? 'page' : slash ? 'slash' : 'tag'
    const query = match[1]!
    const from = $from.pos - query.length - (page ? 2 : 1)
    return this.dismissed === from ? null : { kind, query, from, to: $from.pos }
  }

  dismiss(suggest: Suggest) {
    this.dismissed = suggest.from
    this.options.onUpdate()
  }

  insertLink(suggest: Suggest, title: string) {
    const link = schema.nodes.page_link!.create({ target: title })
    this.view.dispatch(this.view.state.tr.replaceWith(suggest.from, suggest.to, link).insertText(' '))
    this.view.focus()
  }

  insertTag(suggest: Suggest, name: string) {
    this.view.dispatch(this.view.state.tr.insertText(`#${name} `, suggest.from, suggest.to))
    this.view.focus()
  }

  clear(suggest: Suggest) {
    this.view.dispatch(this.view.state.tr.delete(suggest.from, suggest.to))
  }

  async insertImage(file: File) {
    const src = await this.options.uploadImage(file)
    if (!src || this.view.isDestroyed) return
    const alt = file.name.replace(/\.\w+$/, '').replace(/[[\]|\n]/g, ' ')
    this.view.dispatch(this.view.state.tr.replaceSelectionWith(schema.nodes.image!.create({ src, alt })).scrollIntoView())
  }

  target(element: Element): Target | null {
    const { doc, tr } = this.view.state
    const dom = element.closest('.picture, a')
    if (!dom || !this.view.dom.contains(dom)) return null
    let target: Target | null = null
    if (dom.matches('a:not([data-page])')) {
      const from = this.view.posAtDOM(dom, 0)
      const $from = doc.resolve(from)
      const mark = $from.nodeAfter?.marks.find((mark) => mark.type === schema.marks.link)
      const href = mark && safeHref(mark.attrs.href)
      if (!href) return null
      let to = from
      for (let i = $from.index(); i < $from.parent.childCount && mark.isInSet($from.parent.child(i).marks); i++)
        to += $from.parent.child(i).nodeSize
      return { kind: 'link', href, from, to }
    }
    doc.descendants((node, pos) => {
      if (target || !node.isInline || node.isText || this.view.nodeDOM(pos) !== dom) return !target
      if (node.type === schema.nodes.image) target = { kind: 'image', pos, node }
      else if (node.type === schema.nodes.page_link) target = { kind: 'page', name: node.attrs.target.split(/[|#]/)[0].trim(), pos, node }
      return false
    })
    const found = target as { pos: number } | null
    if (found && this.options.editable) this.view.dispatch(tr.setSelection(NodeSelection.create(doc, found.pos)))
    return target
  }

  /** The text could have changed while the menu was open. */
  private locate({ pos, node }: { pos: number; node: Node }): number | null {
    const { doc } = this.view.state
    const same = (other: Node | null) => other?.type === node.type && other.hasMarkup(node.type, node.attrs, other.marks)
    if (pos < doc.content.size && same(doc.nodeAt(pos))) return pos
    let found: number | null = null
    doc.descendants((other, at) => {
      if (found === null && same(other)) found = at
    })
    return found
  }

  setImage(target: Target & { kind: 'image' }, change: { src?: string; title?: string | null; width?: number | null }) {
    const pos = this.locate(target)
    if (pos === null) return
    const { attrs } = target.node
    const { alt, width } = sizeOf(target.node)
    const next = {
      src: change.src ?? attrs.src,
      title: change.title === undefined ? attrs.title : change.title,
      alt: withSize(alt, change.width === undefined ? width : change.width),
    }
    const tr = this.view.state.tr.setNodeMarkup(pos, null, next)
    this.view.dispatch(tr.setSelection(NodeSelection.create(tr.doc, pos)))
    this.view.focus()
  }

  remove(target: Target & { kind: 'image' }) {
    const pos = this.locate(target)
    if (pos !== null) this.view.dispatch(this.view.state.tr.delete(pos, pos + 1))
    this.view.focus()
  }

  /** `null` leaves the words without a link. */
  setLink({ from, to, href: old }: Target & { kind: 'link' }, href: string | null) {
    const { doc, tr } = this.view.state
    const link = schema.marks.link!
    if (to > doc.content.size || !doc.resolve(from).nodeAfter?.marks.some((mark) => mark.type === link && mark.attrs.href === old)) return
    tr.removeMark(from, to, link)
    if (href) tr.addMark(from, to, link.create({ href }))
    this.view.dispatch(tr)
    this.view.focus()
  }

  unlinkPage(target: Target & { kind: 'page' }) {
    const pos = this.locate(target)
    if (pos !== null) this.view.dispatch(this.view.state.tr.replaceWith(pos, pos + 1, schema.text(linkLabel(target.node.attrs.target))))
    this.view.focus()
  }

  /** The top-level block at this height, and its number for AI: the 5 in `[page#5]`. */
  blockAt(y: number): { top: number; number: number } | null {
    const { doc } = this.view.state
    let found: { top: number; index: number } | null = null
    doc.forEach((_, offset, index) => {
      const dom = this.view.nodeDOM(offset)
      if (!(dom instanceof HTMLElement)) return
      const box = dom.getBoundingClientRect()
      if (y >= box.top && y <= box.bottom) found = { top: box.top, index }
    })
    if (!found) return null
    const { top, index } = found as { top: number; index: number }
    const { text, starts } = this.source.serialize(doc)
    const start = starts[index]!
    const number = block_starts(text).findLastIndex((at) => at <= start) + 1
    return number && text.length > start ? { top, number } : null
  }

  private takeImages(data: DataTransfer | null): boolean {
    const images = [...(data?.files ?? [])].filter(isImage)
    if (!images.length || !this.options.editable || data?.getData('text/plain')) return false
    void (async () => {
      for (const file of images) await this.insertImage(file)
    })()
    return true
  }

  private click(event: MouseEvent): boolean {
    const tag = (event.target as Element).closest?.<HTMLElement>('[data-tag]')?.dataset.tag
    if (tag) {
      this.options.openTag(tag)
      return true
    }
    const link = (event.target as Element).closest?.('a')
    if (!link) return false
    event.preventDefault()
    const page = link.dataset.page
    if (page) this.options.openPage(page)
    else {
      const href = safeHref(link.getAttribute('href') ?? '')
      if (href) window.open(href, '_blank', 'noopener,noreferrer')
    }
    return true
  }

  /** The placeholder, and which source block is being edited. */
  private hints(): Plugin {
    return new Plugin({
      props: {
        decorations: (state) => {
          const { $from } = state.selection
          if (!this.options.editable || !$from.depth) return null
          const range = [$from.before(), $from.after()] as const
          const only = state.doc.childCount === 1
          const hints = []
          if ($from.parent.type.name === 'raw') hints.push(Decoration.node(...range, { class: 'is-open' }))
          if ($from.parent.type.name === 'paragraph' && !$from.parent.content.size && $from.depth === 1)
            hints.push(
              Decoration.node(...range, { class: only ? 'hint hint-always' : 'hint', 'data-hint': this.options.placeholder }),
            )
          return DecorationSet.create(state.doc, hints)
        },
      },
    })
  }
}

/** Tags stay text, so they are typed and copied as usual; here they only look like tags. */
const tagMarks: Plugin<DecorationSet> = new Plugin<DecorationSet>({
  state: {
    init: (_, state) => findTags(state.doc),
    apply: (tr, marks) => (tr.docChanged ? findTags(tr.doc) : marks),
  },
  props: { decorations: (state) => tagMarks.getState(state) },
})

function findTags(doc: Node): DecorationSet {
  const marks: Decoration[] = []
  doc.descendants((block, pos) => {
    if (!block.isTextblock) return true
    if (block.type.spec.code) return false
    // One character for each position, so that places in the text and in the document agree.
    let text = ''
    block.forEach((node) => {
      const hidden = !node.isText || node.marks.some((mark) => mark.type === schema.marks.code)
      text += hidden ? (node.type === schema.nodes.hard_break ? '\n' : '\ufffc').repeat(node.nodeSize) : node.text
    })
    for (const { index, 1: found } of text.matchAll(TAG)) {
      const name = found!.replace(/[/-]+$/, '')
      const from = pos + 1 + index
      if (isTag(name)) marks.push(Decoration.inline(from, from + 1 + name.length, { class: 'tag', 'data-tag': name }))
    }
    return false
  })
  return DecorationSet.create(doc, marks)
}

function image(node: Node, fileUrl: (src: string) => string): NodeView {
  const { alt, width } = sizeOf(node)
  const dom = document.createElement('span')
  dom.className = 'picture'
  const img = document.createElement('img')
  img.src = fileUrl(node.attrs.src)
  img.alt = alt
  if (width) img.style.width = `${width}px`
  dom.append(img)
  if (node.attrs.title) {
    const caption = document.createElement('span')
    caption.className = 'caption'
    caption.textContent = node.attrs.title
    dom.append(caption)
  }
  return { dom }
}

type GetPos = () => number | undefined

class ItemView implements NodeView {
  dom = document.createElement('li')
  contentDOM: HTMLElement
  private box: HTMLInputElement | null = null

  constructor(
    private node: Node,
    view: EditorView,
    getPos: GetPos,
  ) {
    this.contentDOM = this.dom
    if (node.attrs.checked === null) return
    this.dom.className = 'task'
    this.box = document.createElement('input')
    this.box.type = 'checkbox'
    this.box.contentEditable = 'false'
    this.box.disabled = !view.editable
    this.box.addEventListener('mousedown', (e) => e.preventDefault())
    this.box.addEventListener('change', () => {
      const pos = getPos()
      if (pos !== undefined) view.dispatch(view.state.tr.setNodeMarkup(pos, null, { checked: this.box!.checked }))
    })
    this.contentDOM = document.createElement('div')
    this.dom.append(this.box, this.contentDOM)
    this.show()
  }

  private show() {
    if (!this.box) return
    this.box.checked = this.node.attrs.checked
    this.box.ariaLabel = this.node.textContent
    this.dom.dataset.checked = String(this.node.attrs.checked)
  }

  update(node: Node) {
    if (node.type !== this.node.type || (node.attrs.checked === null) !== (this.box === null)) return false
    this.node = node
    this.show()
    return true
  }

  ignoreMutation(m: ViewMutationRecord) {
    return m.type !== 'selection' && this.box !== null && !this.contentDOM.contains(m.target)
  }

  stopEvent(event: Event) {
    return event.target === this.box
  }
}

/** A table is drawn; its source opens when the cursor is inside. */
class RawView implements NodeView {
  dom = document.createElement('div')
  contentDOM = document.createElement('pre')
  private preview = document.createElement('div')

  constructor(
    private node: Node,
    view: EditorView,
    getPos: GetPos,
  ) {
    this.dom.className = 'raw'
    this.preview.className = 'raw-preview'
    this.preview.contentEditable = 'false'
    this.preview.addEventListener('mousedown', (event) => {
      const pos = getPos()
      if (pos === undefined || !view.editable) return
      event.preventDefault()
      view.dispatch(view.state.tr.setSelection(Selection.near(view.state.doc.resolve(pos + 1))))
      view.focus()
    })
    this.dom.append(this.preview, this.contentDOM)
    this.show()
  }

  private show() {
    const html = tableHtml(this.node.textContent)
    // Raw HTML is off in this renderer, so the result has only its own tags.
    this.preview.innerHTML = html ?? ''
    this.dom.toggleAttribute('data-preview', html !== null)
  }

  update(node: Node) {
    if (node.type !== this.node.type) return false
    this.node = node
    this.show()
    return true
  }

  ignoreMutation(m: ViewMutationRecord) {
    return m.type !== 'selection' && !this.contentDOM.contains(m.target)
  }
}
