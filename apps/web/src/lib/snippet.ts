/** A part of a page as plain text: search results are no place for Markdown signs. */
export function plain(markdown: string): string {
  return markdown
    .replace(/^\s*\|?[\s:|-]*-{3}[\s:|-]*$/gm, '')
    .replace(/^\s*(?:#{1,6}|>|[-*+](?: \[[ xX]\])?|```\w*)(?:\s+|$)/gm, '')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[\[(?:[^\]|]*\|)?([^\]]*)\]\]/g, '$1')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\*\*|~~|`/g, '')
    .replace(/[\s|]+/g, ' ')
    .trim()
}

const words = (query: string) =>
  (query.match(/[\p{L}\d]{2,}/gu) ?? []).map((word) => word.slice(0, Math.max(3, word.length - 2)))

/** Splits the text so that every second piece is something that was looked for. */
export function pieces(text: string, query: string): string[] {
  const wanted = words(query)
  return wanted.length ? text.split(new RegExp(`((?<![\\p{L}\\d])(?:${wanted.join('|')})[\\p{L}\\d]*)`, 'giu')) : [text]
}

/** The part of a long text around the first word that was looked for. */
export function around(text: string, query: string, length = 240): string {
  const [before = '', found] = pieces(text, query)
  const start = found && before.length > 80 ? text.indexOf(' ', before.length - 60) + 1 : 0
  return (start ? '… ' : '') + text.slice(start, start + length)
}
