import { expect, test } from 'bun:test'
import { isKeys, pressed, refusal } from '../src/lib/keys'

const none = { metaKey: false, ctrlKey: false, altKey: false, shiftKey: false }

test('keys are the same in every layout', () => {
  expect(pressed({ ...none, key: 'k', code: 'KeyK', metaKey: true }, true)).toBe('mod+k')
  expect(pressed({ ...none, key: 'л', code: 'KeyK', ctrlKey: true }, false)).toBe('mod+k')
  expect(pressed({ ...none, key: 'Dead', code: 'KeyN', metaKey: true, altKey: true }, true)).toBe('mod+alt+n')
  expect(pressed({ ...none, key: '<', code: 'Comma', ctrlKey: true, shiftKey: true }, false)).toBe('mod+shift+,')
  expect(pressed({ ...none, key: '/', code: '', metaKey: true }, true)).toBe('mod+/')
  expect(pressed({ ...none, key: 'Backspace', code: '' }, true)).toBe('backspace')
  // Ctrl is another key on a Mac: it moves around in text.
  expect(pressed({ ...none, key: 'k', code: 'KeyK', ctrlKey: true }, true)).toBe('ctrl+k')
  expect(pressed({ ...none, key: 'Meta', code: 'MetaLeft', metaKey: true }, true)).toBeNull()
  expect(pressed({ ...none, key: 'ń', code: 'KeyN', ctrlKey: true, altKey: true, getModifierState: (m) => m === 'AltGraph' }, false)).toBeNull()
})

test('Firefox reports AltGr for ordinary shortcuts', () => {
  const held = { ...none, code: 'KeyG', altKey: true, getModifierState: (m: string) => m === 'AltGraph' }
  // English, Russian and Kazakh layouts.
  for (const key of ['©', 'п', 'П', 'Dead']) expect(pressed({ ...held, key, metaKey: true }, true)).toBe('mod+alt+g')
  for (const key of ['g', 'п', 'ғ']) expect(pressed({ ...held, key, ctrlKey: true }, false)).toBe('mod+alt+g')
})

test('keys that cannot work are refused', () => {
  expect(refusal('mod+alt+n')).toBeNull()
  expect(refusal('f2')).toBeNull()
  expect(refusal('mod+w')).toBe('keysBrowser')
  expect(refusal('mod+b')).toBe('keysEditor')
  expect(refusal('alt+n')).toBe('keysNeedMod')
  expect(refusal('n')).toBe('keysNeedMod')
  expect([isKeys(''), isKeys('mod+\\'), isKeys('a b'), isKeys(5)]).toEqual([true, true, false, false])
})
