// Code blocks: colors, the language and copying.
import type { Node } from 'prosemirror-model'
import { Plugin } from 'prosemirror-state'
import { Decoration, DecorationSet, type EditorView, type NodeView, type ViewMutationRecord } from 'prosemirror-view'
import { mount, unmount } from 'svelte'
import CodeBar from '../views/CodeBar.svelte'
import type { Span } from './highlight'
import { languageOf, withLanguage } from './languages'
import { schema } from './schema'

/** Longer code would make typing slow. */
const MAX_LENGTH = 50_000

let find: ((language: string, text: string) => Span[]) | null = null
let loading: Promise<void> | null = null
/** Blocks that did not change are the same objects. */
const known = new WeakMap<Node, Span[]>()

const isColored = (node: Node) =>
  node.type === schema.nodes.code_block && node.content.size <= MAX_LENGTH && languageOf(node.attrs.params) !== null

function spansOf(node: Node): Span[] {
  let spans = known.get(node)
  if (!spans) known.set(node, (spans = find!(languageOf(node.attrs.params)!, node.textContent)))
  return spans
}

function paint(doc: Node): DecorationSet {
  const marks: Decoration[] = []
  doc.descendants((node, pos) => {
    if (find && isColored(node))
      for (const { from, to, kind } of spansOf(node)) marks.push(Decoration.inline(pos + 1 + from, pos + 1 + to, { class: `code-${kind}` }))
    return !node.isTextblock
  })
  return DecorationSet.create(doc, marks)
}

function needed(doc: Node): boolean {
  let found = false
  doc.descendants((node) => ((found ||= isColored(node)), !found && !node.isTextblock))
  return found
}

export const codeColors: Plugin<DecorationSet> = new Plugin<DecorationSet>({
  state: {
    init: (_, state) => paint(state.doc),
    apply: (tr, marks) => (tr.docChanged || tr.getMeta(codeColors) ? paint(tr.doc) : marks),
  },
  props: { decorations: (state) => codeColors.getState(state) },
  view: (view) => {
    const load = () => {
      if (find || !needed(view.state.doc)) return
      loading ??= import('./highlight').then((module) => void (find = module.highlight))
      // Without colors the code is still there. The next change tries again.
      loading.then(
        () => view.isDestroyed || view.dispatch(view.state.tr.setMeta(codeColors, true).setMeta('addToHistory', false)),
        () => (loading = null),
      )
    }
    load()
    return { update: (_, before) => void (before.doc !== view.state.doc && load()) }
  },
})

export class CodeView implements NodeView {
  dom = document.createElement('div')
  contentDOM = document.createElement('code')
  private bar = document.createElement('div')
  private controls: ReturnType<typeof CodeBar>

  constructor(
    private node: Node,
    view: EditorView,
    getPos: () => number | undefined,
    copy: (text: string) => void,
  ) {
    this.dom.className = 'code-block'
    this.bar.className = 'code-bar'
    this.bar.contentEditable = 'false'
    const pre = document.createElement('pre')
    pre.append(this.contentDOM)
    this.dom.append(this.bar, pre)
    this.controls = mount(CodeBar, {
      target: this.bar,
      props: {
        params: node.attrs.params,
        editable: view.editable,
        oncopy: () => copy(this.node.textContent),
        onchange: (language: string) => {
          const pos = getPos()
          if (pos === undefined) return
          view.dispatch(view.state.tr.setNodeAttribute(pos, 'params', withLanguage(this.node.attrs.params, language)))
        },
      },
    }) as ReturnType<typeof CodeBar>
  }

  update(node: Node) {
    if (node.type !== this.node.type) return false
    this.node = node
    this.controls.show(node.attrs.params)
    return true
  }

  stopEvent(event: Event) {
    return this.bar.contains(event.target as HTMLElement)
  }

  ignoreMutation(m: ViewMutationRecord) {
    return !this.contentDOM.contains(m.target)
  }

  destroy() {
    void unmount(this.controls)
  }
}
