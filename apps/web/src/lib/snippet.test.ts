import { expect, test } from 'bun:test'
import { around, pieces, plain } from './snippet'

test('Markdown signs are removed, words are kept', () => {
  expect(plain('| Call | Timeout |\n| --- | --- |\n| capture | 30 s |')).toBe('Call Timeout capture 30 s')
  expect(plain('## Title\n- [x] Tell [[Support|the team]]\n> **now** `x`')).toBe('Title Tell the team now x')
  expect(plain('See [docs](https://a.b) ![p](/files/x.png)')).toBe('See docs')
  expect(plain('a - b * c\n---\nd')).toBe('a - b * c d')
})

test('the found word is marked and visible', () => {
  expect(pieces('Two timeouts here', 'timeout')).toEqual(['Two ', 'timeouts', ' here'])
  const text = `${'word '.repeat(60)}timeout is ten`
  expect(around(text, 'timeout')).toStartWith('… word')
  expect(around(text, 'timeout')).toContain('timeout is ten')
  expect(around('short timeout', 'timeout')).toBe('short timeout')
})
