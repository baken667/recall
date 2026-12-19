import type { Node } from 'prosemirror-model'

/** Finds the place in the new document that a person would call the same. */
export function mapPosition(before: Node, after: Node, pos: number): number {
  const index = Math.min(before.resolve(pos).index(0), before.childCount - 1)
  const block = before.child(index)
  const offset = pos - startOf(before, index)

  const same = nearest(after, block, index)
  if (same !== null) return startOf(after, same) + offset

  // The block itself was changed. It still follows the same neighbor.
  const neighbor = index > 0 ? nearest(after, before.child(index - 1), index - 1) : -1
  const next = Math.min(neighbor === null ? index : neighbor + 1, after.childCount - 1)
  const start = startOf(after, next)
  const changed = after.child(next)
  const from = block.content.findDiffStart(changed.content)
  const to = block.content.findDiffEnd(changed.content)
  const inside = offset - 1
  let moved = inside
  if (from !== null && to && inside > from)
    moved = inside >= to.a ? inside + to.b - to.a : Math.min(inside, Math.max(from, to.b))
  return Math.max(0, Math.min(after.content.size, start + 1 + Math.max(0, Math.min(moved, changed.content.size))))
}

function startOf(doc: Node, index: number): number {
  let pos = 0
  for (let i = 0; i < index; i++) pos += doc.child(i).nodeSize
  return pos
}

function nearest(doc: Node, block: Node, index: number): number | null {
  let best: number | null = null
  doc.forEach((node, _, i) => {
    if (node.eq(block) && (best === null || Math.abs(i - index) < Math.abs(best - index))) best = i
  })
  return best
}
