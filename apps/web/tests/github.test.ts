import { expect, test } from 'bun:test'
import { isRegular } from '../src/lib/github'

test('only people who come back are regulars', () => {
  const kept = new Map<string, string>()
  const store = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) }
  const days = ['Mon', 'Mon', 'Tue', 'Tue', 'Fri', 'Sun'].map((day) => isRegular(store, day))
  expect(days).toEqual([false, false, false, false, true, true])
  expect(kept.get('days')).toBe('Mon|Tue|Fri')
})
