import { Schema, type DOMOutputSpec, type Node } from 'prosemirror-model'
import { schema as base } from 'prosemirror-markdown'

/** Addresses that are safe to open. Pasted HTML can contain `javascript:`. */
export function safeHref(href: string): string | null {
  return /^(https?:|mailto:|\/(?!\/)|#)/i.test(href) ? href : null
}

/** What a person typed as an address. */
export function toHref(text: string): string | null {
  const href = text.trim()
  return safeHref(href) ?? (/^[\w-]+(\.[\w-]+)+/.test(href) ? `https://${href}` : null)
}

/** `Page|label` is shown as `label`. */
export function linkLabel(target: string): string {
  return target.split('|')[1]?.trim() || target
}

export const schema = new Schema({
  nodes: base.spec.nodes
    .update('bullet_list', {
      ...base.spec.nodes.get('bullet_list'),
      attrs: { tight: { default: true } },
    })
    .update('ordered_list', {
      ...base.spec.nodes.get('ordered_list'),
      attrs: { order: { default: 1 }, tight: { default: true } },
    })
    .update('list_item', {
      content: 'block+',
      defining: true,
      attrs: { checked: { default: null } },
      parseDOM: [
        {
          tag: 'li',
          getAttrs: (dom: HTMLElement) => ({
            checked: dom.dataset.checked ? dom.dataset.checked === 'true' : null,
          }),
        },
      ],
      toDOM: (node: Node): DOMOutputSpec => [
        'li',
        node.attrs.checked === null ? {} : { 'data-checked': String(node.attrs.checked) },
        0,
      ],
    })
    // A line break inside a paragraph: hard is `\` at the end of the line, soft is just a new line.
    .update('hard_break', {
      inline: true,
      group: 'inline',
      selectable: false,
      attrs: { soft: { default: false } },
      parseDOM: [{ tag: 'br', getAttrs: (dom: HTMLElement) => ({ soft: dom.dataset.soft !== undefined }) }],
      toDOM: (node: Node): DOMOutputSpec => ['br', node.attrs.soft ? { 'data-soft': '' } : {}],
    })
    // What the editor has no form for, such as tables and HTML, stays as source.
    .addToEnd('raw', {
      group: 'block',
      content: 'text*',
      marks: '',
      code: true,
      defining: true,
      parseDOM: [{ tag: 'pre[data-raw]', preserveWhitespace: 'full' }],
      toDOM: (): DOMOutputSpec => ['pre', { 'data-raw': '' }, 0],
    })
    .addToEnd('page_link', {
      group: 'inline',
      inline: true,
      atom: true,
      attrs: { target: {} },
      parseDOM: [
        { tag: 'a[data-page]', priority: 60, getAttrs: (dom: HTMLElement) => ({ target: dom.dataset.page }) },
      ],
      toDOM: (node: Node): DOMOutputSpec => [
        'a',
        { 'data-page': node.attrs.target, class: 'page-link' },
        linkLabel(node.attrs.target),
      ],
      leafText: (node: Node) => `[[${node.attrs.target}]]`,
    }),
  marks: base.spec.marks
    .update('link', {
      attrs: { href: {}, title: { default: null } },
      inclusive: false,
      parseDOM: [
        {
          tag: 'a[href]',
          getAttrs: (dom: HTMLElement) => {
            const href = safeHref(dom.getAttribute('href') ?? '')
            return href !== null && { href, title: dom.getAttribute('title') }
          },
        },
      ],
      toDOM: (mark) => [
        'a',
        { href: safeHref(mark.attrs.href), title: mark.attrs.title, rel: 'noopener noreferrer nofollow' },
      ],
    })
    .addToEnd('strike', {
      parseDOM: [{ tag: 's' }, { tag: 'del' }, { tag: 'strike' }],
      toDOM: (): DOMOutputSpec => ['s'],
    }),
})
