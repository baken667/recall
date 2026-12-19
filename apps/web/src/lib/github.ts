// Where Recall lives. Nothing is asked from GitHub until a person opens a link.
const REPO = 'https://github.com/baken667/recall'

export const github = {
  repo: REPO,
  author: 'https://github.com/baken667',
  issues: `${REPO}/issues/new/choose`,
  releases: `${REPO}/releases`,
}

const DAYS = 'days'
const ENOUGH = 3

/** Counts days when Recall was opened in this browser. True on the third one and later. */
export function isRegular(store: Pick<Storage, 'getItem' | 'setItem'> = localStorage, today = new Date().toDateString()): boolean {
  const days = new Set((store.getItem(DAYS) ?? '').split('|').filter(Boolean))
  if (days.size < ENOUGH) store.setItem(DAYS, [...days.add(today)].join('|'))
  return days.size >= ENOUGH
}
