// Shortcuts as text: `mod+alt+n`. `mod` is ⌘ on a Mac and Ctrl elsewhere.
import { isMac } from '@recall/ui'

const CODES: Record<string, string> = {
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Minus: '-',
  Equal: '=',
  Backquote: '`',
  Backspace: 'backspace',
  Delete: 'delete',
  Enter: 'enter',
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
}

type Pressed = Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'> &
  Partial<Pick<KeyboardEvent, 'getModifierState'>>

/** Keyboards on the screen and the like do not tell the place of a key. */
const named = (key: string): string | undefined =>
  Object.values(CODES).find((name) => name === key) ?? CODES[key] ?? /^(\d|F\d{1,2})$/.exec(key)?.[0].toLowerCase()

/** `null` while only ⌘ and the like are held, and for characters that need AltGr. */
export function pressed(event: Pressed, mac = isMac): string | null {
  // Firefox calls ⌥ on a Mac and Ctrl+Alt on Windows AltGr too, so there it matters what is typed.
  const typed = !/^([a-z\d]|\p{Script=Cyrillic}|.{2,})$/iu.test(event.key)
  if (!mac && typed && event.getModifierState?.('AltGraph')) return null
  // The letter printed on the key; with a Russian layout or ⌥ the place of the key tells it.
  const letter = /^[a-z]$/i.test(event.key) ? event.key.toLowerCase() : /^Key([A-Z])$/.exec(event.code)?.[1]!.toLowerCase()
  const key = letter ?? /^Digit(\d)$/.exec(event.code)?.[1] ?? CODES[event.code] ?? /^F\d{1,2}$/.exec(event.code)?.[0].toLowerCase() ?? (event.code ? undefined : named(event.key))
  if (!key) return null
  const parts = [
    (mac ? event.metaKey : event.ctrlKey) && 'mod',
    mac && event.ctrlKey && 'ctrl',
    event.altKey && 'alt',
    event.shiftKey && 'shift',
    key,
  ]
  return parts.filter(Boolean).join('+')
}

/** Browsers never give these to a page, or everyone expects them to do the usual thing. */
const BROWSER = new Set(
  ['n', 't', 'w', 'q', 'r', 'l', 'h', 'm', 'c', 'v', 'x', 'a', 'f', 'p', 'shift+n', 'shift+t', 'shift+w', 'shift+r', 'shift+q', 'shift+v', 'alt+i', 'alt+j', 'alt+c', 'alt+u', 'shift+i', 'shift+j', 'shift+c']
    .map((keys) => `mod+${keys}`)
    .concat('f5', 'f11', 'f12'),
)
/** The same as in editor/commands.ts. */
export const EDITOR = {
  bold: 'mod+b',
  italic: 'mod+i',
  strike: 'mod+shift+x',
  inlineCode: 'mod+e',
  undo: 'mod+z',
  redo: 'mod+shift+z',
  text: 'mod+alt+0',
  heading1: 'mod+alt+1',
  heading2: 'mod+alt+2',
  heading3: 'mod+alt+3',
}

export type Refusal = 'keysNeedMod' | 'keysBrowser' | 'keysEditor'

/** Why the shortcut cannot be used, `null` if it can. */
export function refusal(keys: string): Refusal | null {
  if (BROWSER.has(keys)) return 'keysBrowser'
  if ([...Object.values(EDITOR), 'mod+y', 'mod+enter', 'mod+backspace'].includes(keys)) return 'keysEditor'
  // Anything else would get in the way of typing.
  return /^(mod|ctrl)\+/.test(keys) || /^(shift\+)?f\d{1,2}$/.test(keys) ? null : 'keysNeedMod'
}

export const isKeys = (text: unknown): text is string =>
  typeof text === 'string' && text.length < 40 && (text === '' || /^((mod|ctrl|alt|shift)\+)*\S+$/.test(text))
