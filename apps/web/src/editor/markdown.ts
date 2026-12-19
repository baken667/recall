// Markdown to the editor and back. Blocks nobody touched keep their exact source, so opening
// a page or fixing one word never reformats the rest.

import MarkdownIt from 'markdown-it'
import { defaultMarkdownSerializer, MarkdownParser, MarkdownSerializer } from 'prosemirror-markdown'
import type { Mark, Node } from 'prosemirror-model'
import { schema } from './schema'

type Markdown = InstanceType<typeof MarkdownIt>
type Tokens = ReturnType<Markdown['parse']>
type Token = Tokens[number]

const md = new MarkdownIt({ html: true, linkify: true })
// Inline HTML is shown as text.
md.disable('html_inline')
md.linkify.set({ fuzzyLink: false, fuzzyEmail: false })

md.inline.ruler.before('link', 'page_link', (state, silent) => {
  const match = /^\[\[([^[\]\n]+)\]\]/.exec(state.src.slice(state.pos, state.pos + 400))
  if (!match) return false
  if (!silent) state.push('page_link', '', 0).content = match[1]!
  state.pos += match[0].length
  return true
})

md.core.ruler.push('tasks', (state) => {
  state.tokens.forEach((item, i) => {
    const inline = state.tokens[i + 2]
    if (item.type !== 'list_item_open' || inline?.type !== 'inline') return
    const first = inline.children?.[0]
    const box = first?.type === 'text' && /^\[([ xX])\] /.exec(first.content)
    if (!box) return
    item.meta = { checked: box[1] !== ' ' }
    first.content = first.content.slice(box[0].length)
  })
})

const parser = new MarkdownParser(schema, { parse: (tokens: unknown) => tokens } as unknown as Markdown, {
  blockquote: { block: 'blockquote' },
  paragraph: { block: 'paragraph' },
  list_item: { block: 'list_item', getAttrs: (t) => ({ checked: t.meta?.checked ?? null }) },
  bullet_list: { block: 'bullet_list', getAttrs: (_, tokens, i) => ({ tight: isTight(tokens, i) }) },
  ordered_list: {
    block: 'ordered_list',
    getAttrs: (t, tokens, i) => ({ order: Number(t.attrGet('start') ?? 1), tight: isTight(tokens, i) }),
  },
  heading: { block: 'heading', getAttrs: (t) => ({ level: Number(t.tag.slice(1)) }) },
  code_block: { block: 'code_block', noCloseToken: true },
  fence: { block: 'code_block', getAttrs: (t) => ({ params: t.info }), noCloseToken: true },
  hr: { node: 'horizontal_rule' },
  image: {
    node: 'image',
    getAttrs: (t) => ({ src: t.attrGet('src'), title: t.attrGet('title'), alt: t.content || null }),
  },
  page_link: { node: 'page_link', getAttrs: (t) => ({ target: t.content }) },
  hardbreak: { node: 'hard_break' },
  softbreak: { node: 'hard_break', getAttrs: () => ({ soft: true }) },
  em: { mark: 'em' },
  strong: { mark: 'strong' },
  s: { mark: 'strike' },
  link: { mark: 'link', getAttrs: (t) => ({ href: t.attrGet('href'), title: t.attrGet('title') || null }) },
  code_inline: { mark: 'code', noCloseToken: true },
})

function isTight(tokens: readonly Token[], i: number): boolean {
  while (++i < tokens.length) if (tokens[i]!.type !== 'list_item_open') return tokens[i]!.hidden
  return false
}

const KNOWN = new Set([
  ...['blockquote', 'paragraph', 'list_item', 'bullet_list', 'ordered_list', 'heading', 'em', 'strong', 's', 'link'],
  ...['code_block', 'fence', 'hr', 'image', 'page_link', 'hardbreak', 'softbreak', 'code_inline', 'text', 'inline'],
])

const isKnown = (token: Token): boolean =>
  KNOWN.has(token.type.replace(/_(open|close)$/, '')) && (token.children ?? []).every(isKnown)

function isBareUrl(link: Mark, parent: Node, index: number): boolean {
  const text = parent.child(index)
  const next = index + 1 < parent.childCount ? parent.child(index + 1) : null
  return (
    !link.attrs.title &&
    /^https?:\/\/\S+$/.test(link.attrs.href) &&
    text.text === link.attrs.href &&
    !(next && link.isInSet(next.marks))
  )
}

/** `#my_tag` must not become `#my\\_tag`. */
const keepTags = (escaped: string) =>
  escaped.replace(/(?<=^|\s)#(?:[\p{Alphabetic}\p{N}/-]|\\?_)+/gu, (tag) => tag.replaceAll('\\_', '_'))

const { nodes, marks } = defaultMarkdownSerializer
const serializer = new MarkdownSerializer(
  {
    ...nodes,
    bullet_list: (state, node) => state.renderList(node, '  ', () => '- '),
    list_item(state, node) {
      if (node.attrs.checked !== null) state.write(node.attrs.checked ? '[x] ' : '[ ] ')
      state.renderContent(node)
    },
    raw(state, node) {
      state.text(node.textContent, false)
      state.closeBlock(node)
    },
    page_link: (state, node) => state.write(`[[${node.attrs.target}]]`),
    hard_break(state, node, parent, index) {
      // A break at the end of a paragraph means nothing.
      for (let i = index + 1; i < parent.childCount; i++)
        if (parent.child(i).type !== node.type) return state.write(node.attrs.soft ? '\n' : '\\\n')
    },
    text(state, node, parent, index) {
      const raw = (state as { inAutolink?: boolean }).inAutolink
      const newLine = index > 0 && parent.child(index - 1).type.name === 'hard_break'
      // A line that starts with `- ` after a break would turn into a list.
      if (newLine && !raw && !node.marks.length) state.write(keepTags(state.esc(node.text!, true)))
      else {
        const { esc } = state
        state.esc = (text, start) => keepTags(esc.call(state, text, start))
        state.text(node.text!, !raw)
        state.esc = esc
      }
    },
  },
  {
    ...marks,
    strike: { open: '~~', close: '~~', mixable: true, expelEnclosingWhitespace: true },
    link: {
      open(state, mark, parent, index) {
        const bare = isBareUrl(mark, parent, index)
        ;(state as { inAutolink?: boolean }).inAutolink = bare
        return bare ? '' : '['
      },
      close(state, mark) {
        const s = state as { inAutolink?: boolean }
        const bare = s.inAutolink
        s.inAutolink = undefined
        if (bare) return ''
        const title = mark.attrs.title ? ` "${mark.attrs.title.replace(/"/g, '\\"')}"` : ''
        const href = mark.attrs.href.replace(/[()"]/g, '\\$&')
        return `](${/\s/.test(href) ? `<${mark.attrs.href}>` : href}${title})`
      },
      mixable: true,
    },
  },
)

interface Part {
  node: Node
  source: string
  /** Blank space between the previous block and this one. */
  before: string
}

function raw(text: string): Node {
  return schema.nodes.raw!.create(null, text ? schema.text(text) : null)
}

function split(text: string): { parts: Part[]; tail: string } {
  const parts: Part[] = []
  let end = 0
  const add = (node: Node, from: number, to: number) => {
    const source = text.slice(from, to).trimEnd()
    parts.push({ node, source, before: text.slice(end, from) })
    end = from + source.length
  }
  /** Text the parser has no tokens for, such as `[1]: https://…`. */
  const gap = (to: number) => {
    const skipped = text.slice(end, to)
    if (!skipped.trim()) return
    // Keeps indentation of the first line.
    const from = end + (/^(?:[^\S\n]*\n)*/.exec(skipped)?.[0].length ?? 0)
    add(raw(text.slice(from, to).trimEnd()), from, to)
  }

  const front = /^---\n[\s\S]*?\n---(?=\n|$)/.exec(text)?.[0]
  if (front) add(raw(front), 0, front.length)
  const offset = end

  const lines = [offset]
  for (let i = offset; i < text.length; i++) if (text[i] === '\n') lines.push(i + 1)
  const at = (line: number) => lines[line] ?? text.length

  const tokens = md.parse(text.slice(offset), {})
  for (let i = 0; i < tokens.length; ) {
    let last = i
    for (let depth = tokens[i]!.nesting; depth > 0; ) depth += tokens[++last]!.nesting
    const group = tokens.slice(i, last + 1)
    i = last + 1
    const [from, to] = group[0]!.map!
    gap(at(from))
    const source = text.slice(at(from), at(to)).trimEnd()
    const parsed = group.every(isKnown) && parser.parse(group as unknown as string)
    add(parsed && parsed.childCount === 1 ? parsed.child(0) : raw(source), at(from), at(to))
  }
  gap(text.length)
  return { parts, tail: text.slice(end) }
}

export class Source {
  private known = new WeakMap<Node, { source: string; before: string; previous: Node | null }>()
  private tail = '\n'

  parse(text: string): Node {
    const { parts, tail } = split(text)
    const nodes = parts.length ? parts.map((p) => p.node) : [schema.nodes.paragraph!.create()]
    const doc = schema.nodes.doc!.create(null, nodes)
    this.remember(doc, parts, tail)
    return doc
  }

  private remember(doc: Node, parts: Part[], tail: string) {
    this.tail = parts.length ? tail : '\n'
    let previous: Node | null = null
    doc.forEach((node, _, i) => {
      const part = parts[i]
      if (part) this.known.set(node, { source: part.source, before: part.before, previous })
      previous = node
    })
  }

  /** The text, and where each top-level block starts in it. */
  serialize(doc: Node): { text: string; starts: number[] } {
    let text = ''
    let previous: Node | null = null
    const starts: number[] = []
    doc.forEach((node) => {
      const known = this.known.get(node)
      const source = known?.source ?? serializer.serialize(wrap(node)).replace(/^\n+|\s+$/g, '')
      const same = known && known.previous === previous
      if (source) text += same ? known.before : previous ? '\n\n' : ''
      starts.push(text.length)
      if (!source) return
      text += source
      previous = node
    })
    return { text: text && text + this.tail, starts }
  }

  /** The fewest whole blocks to replace to get from `doc` to `text`. */
  diff(doc: Node, text: string): { from: number; to: number; nodes: Node[]; done: (doc: Node) => void } {
    const { parts, tail } = split(text)
    const same = (i: number, j: number) => {
      const node = doc.child(i)
      const source = this.known.get(node)?.source
      return source === undefined ? node.eq(parts[j]!.node) : source === parts[j]!.source
    }
    const [a, b] = [doc.childCount, parts.length]
    let start = 0
    while (start < a && start < b && same(start, start)) start++
    let end = 0
    while (end < a - start && end < b - start && same(a - 1 - end, b - 1 - end)) end++
    let from = 0
    for (let i = 0; i < start; i++) from += doc.child(i).nodeSize
    let to = doc.content.size
    for (let i = 0; i < end; i++) to -= doc.child(a - 1 - i).nodeSize
    const nodes = parts.slice(start, b - end).map((p) => p.node)
    if (!b) nodes.push(schema.nodes.paragraph!.create())
    return { from, to, nodes, done: (next) => this.remember(next, parts, tail) }
  }
}

const wrap = (node: Node) => schema.nodes.doc!.create(null, node)

export function toMarkdown(doc: Node): string {
  return serializer.serialize(doc)
}

/** Safe HTML of a table, `null` for other blocks. */
const tables = new MarkdownIt({ html: false, linkify: true })
export function tableHtml(source: string): string | null {
  return tables.parse(source, {})[0]?.type === 'table_open' ? tables.render(source) : null
}
