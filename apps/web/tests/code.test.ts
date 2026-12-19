import { expect, test } from 'bun:test'
import { highlight, lowlight } from '../src/editor/highlight'
import { languageOf, languages, withLanguage } from '../src/editor/languages'
import { Source } from '../src/editor/markdown'

test('every language in the list has a grammar', () => {
  for (const id of Object.keys(languages)) expect(lowlight.registered(id), id).toBe(true)
})

test('languages are known by their other names', () => {
  expect(['ts', 'Rust', 'c++', 'js title=a.js', 'svelte', 'mermaid', '', 'constructor'].map(languageOf)).toEqual([
    ...['typescript', 'rust', 'cpp', 'javascript', 'html'],
    ...[null, null, null],
  ])
  expect(withLanguage('js title=a.js', 'rust')).toBe('rust title=a.js')
  expect(withLanguage('js title=a.js', '')).toBe('')
  expect(withLanguage('', 'go')).toBe('go')
})

test('colors are where the words are', () => {
  const code = 'let a = `x${1}` // да 🦊\nreturn "ok"'
  const found = highlight('javascript', code).map(({ from, to, kind }) => [kind, code.slice(from, to)])
  expect(found).toContainEqual(['keyword', 'let'])
  expect(found).toContainEqual(['number', '1'])
  expect(found).toContainEqual(['comment', '// да 🦊'])
  expect(found).toContainEqual(['string', '"ok"'])
})

test('a new language changes only the fence', () => {
  const source = new Source()
  const text = '# One\n\n```js\na\n```\n\n* two\n'
  const doc = source.parse(text)
  const block = doc.child(1)
  const changed = doc.copy(doc.content.replaceChild(1, block.type.create({ params: 'rust' }, block.content)))
  expect(source.serialize(changed).text).toBe(text.replace('js', 'rust'))
})
