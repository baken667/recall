import { expect, test } from 'bun:test'
import { themes } from './themes'

const css = await Bun.file(new URL('theme.css', import.meta.url)).text()

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = parseInt(hex.slice(at, at + 2), 16) / 255
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function contrast(a: string, b: string): number {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y) as [number, number]
  return (high + 0.05) / (low + 0.05)
}

const pairs = ['paper', 'shelf', 'raised'].flatMap((ground) => ['ink', 'faded', 'link', 'alarm'].map((text) => [text, ground]))
pairs.push(['ink', 'marker'], ...['keyword', 'string', 'number', 'title'].map((part) => [`code-${part}`, 'shelf']))

for (const { id } of themes)
  test(`${id} is readable`, () => {
    const block = css.match(new RegExp(`\\[data-theme='${id}'\\] \\{([^}]*)\\}`))![1]!
    const colors = [...block.matchAll(/--([\w-]+): light-dark\((#\w{6}), (#\w{6})\)/g)]
    for (const mode of [2, 3]) {
      const color = Object.fromEntries(colors.map((found) => [found[1], found[mode]!]))
      for (const [text, ground] of pairs)
        expect(contrast(color[text!]!, color[ground!]!), `${text} on ${ground}`).toBeGreaterThanOrEqual(4.5)
      // Muted text has to look muted next to the main one.
      expect(contrast(color.ink!, color.faded!), 'faded next to ink').toBeGreaterThanOrEqual(1.9)
      // A switch or an outline, not text.
      expect(contrast(color.accent!, color.paper!), 'accent on paper').toBeGreaterThanOrEqual(3)
    }
  })
