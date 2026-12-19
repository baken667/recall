// Movements that CSS cannot do: something leaves the page after Svelte has let it go.
import { prefersReducedMotion } from 'svelte/motion'

const soft = (t: number) => 1 - (1 - t) ** 3

/** For `out:` of things that come in with the `popup` or `scrim` class. */
export const fade = (_: Element, { duration = 140 }: { duration?: number } = {}) => ({
  duration: prefersReducedMotion.current ? 0 : duration,
  css: (t: number) => `opacity:${t};pointer-events:none`,
})

/** A row of a list that opens or closes. `on` is asked each time: a list also changes by itself. */
export const unfold = (node: Element, { on }: { on: () => boolean }) => {
  if (!on() || prefersReducedMotion.current) return { duration: 0 }
  const height = parseFloat(getComputedStyle(node).height)
  return { duration: 180, easing: soft, css: (t: number) => `height:${t * height}px;opacity:${t};overflow:hidden` }
}
