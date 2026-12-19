import { expect, test } from 'bun:test'
import { chain, parentOf, rows } from './folders'

test('folders come first and closed ones hide their pages', () => {
  const page = (title: string, folder = '') => ({ id: title, title, folder })
  const pages = [page('b'), page('a 10'), page('a 2'), page('in', 'Work'), page('deep', 'Work/Plans')]
  const show = (open: string[]) =>
    rows(['Work', 'Work/Plans', 'Art'], pages, new Set(open)).map((row) =>
      '  '.repeat(row.depth) + (row.kind === 'page' ? row.page.title : `${row.name}/`),
    )
  expect(show([])).toEqual(['Art/', 'Work/', 'a 2', 'a 10', 'b'])
  expect(show(['Work'])).toEqual(['Art/', 'Work/', '  Plans/', '  in', 'a 2', 'a 10', 'b'])
  expect(chain('Work/Plans')).toEqual(['Work', 'Work/Plans'])
  expect(chain('')).toEqual([])
  expect(parentOf('Work')).toBe('')
})
