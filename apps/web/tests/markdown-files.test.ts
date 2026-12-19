import { expect, test } from 'bun:test'
import { strFromU8, unzipSync } from 'fflate'
import { entries, inBatches, isRecallArchive, markdownFile, pack, pagesOf, picturesIn, relink, uploaded, withoutRoot } from '../src/lib/markdown-files'

test('pages are named after files', () => {
  const pages = pagesOf(['b/Plan.md', 'a/Plan.md', 'x.png', 'What [now] #1.markdown'])
  expect(pages.map((page) => [page.folder, page.title])).toEqual([
    ['', 'What now 1'],
    ['a', 'Plan'],
    ['b', 'b/Plan'],
  ])
})

test('pictures and neighbors are found by links', () => {
  const pages = pagesOf(['notes/One.md', 'notes/deep/Two words.md'])
  const paths = ['notes/img/a b.png', 'other/c.png']
  const text = [
    '![A|300](img/a%20b.png "Caption") and [two](deep/Two%20words.md#part)',
    '![[c.png|200]] ![gone](no.png) [site](https://example.com/One.md) [[One]]',
  ].join('\n')
  expect(picturesIn(text, 'notes/One.md', paths)).toEqual(paths)
  const pictures = new Map([
    [paths[0]!, '/files/1.png'],
    [paths[1]!, '/files/2.png'],
  ])
  expect(relink(text, 'notes/One.md', pictures, pages)).toBe(
    [
      '![A|300](/files/1.png "Caption") and [[Two words|two]]',
      '![c|200](/files/2.png) ![gone](no.png) [site](https://example.com/One.md) [[One]]',
    ].join('\n'),
  )
})

test('what was exported can be imported', async () => {
  const text = 'Hi\n\n![x](/files/ab12.png)\n'
  expect(uploaded(text)).toEqual(['files/ab12.png'])
  expect(pack('Page', 'Hi\n', new Map()).name).toBe('Page.md')
  const packed = pack('Page', text, new Map([['files/ab12.png', new Uint8Array([1, 2])]]))
  expect(strFromU8(unzipSync(packed.data)['Page.md']!)).toBe('Hi\n\n![x](files/ab12.png)\n')
  const back = await entries([new File([packed.data as Uint8Array<ArrayBuffer>], packed.name)])
  const paths = back.map((entry) => entry.path).sort()
  expect(paths).toEqual(['Page.md', 'files/ab12.png'])
  expect(relink(strFromU8(back.find((e) => e.path === 'Page.md')!.data), 'Page.md', new Map([['files/ab12.png', '/files/ab12.png']]), [])).toBe(text)
})

test('a large import is sent in parts', () => {
  const page = (size: number) => ({ text: 'x'.repeat(size) })
  expect(inBatches([page(6), page(5), page(5), page(20), page(1)], 10).map((batch) => batch.length)).toEqual([1, 2, 1, 1])
})

test('one page is always one file', () => {
  const file = markdownFile('Page', '![x](/files/ab12.png) /files/no.png', (src) => `https://kb.example.com/v1${src}`)
  expect([file.name, strFromU8(file.data)]).toEqual(['Page.md', '![x](https://kb.example.com/v1/files/ab12.png) /files/no.png'])
})

test('archives are told apart', async () => {
  const entry = (path: string) => ({ path, data: new Uint8Array() })
  expect(withoutRoot([entry('Vault/a.md'), entry('Vault/b/c.md')])).toEqual({ name: 'Vault', found: [entry('a.md'), entry('b/c.md')] })
  expect(withoutRoot([entry('a.md'), entry('b/c.md')]).name).toBe('')
  expect(await isRecallArchive(new Blob([`${'x'.repeat(30)}recall.json{`]))).toBe(true)
  expect(await isRecallArchive(new Blob(['# Text']))).toBe(false)
})
