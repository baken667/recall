import { themes, type ThemeId } from '@recall/ui'
import { MediaQuery } from 'svelte/reactivity'
import { account } from './api'
import { isKeys } from './keys'
import { languages, setLanguage, type Language } from './i18n.svelte'

/** Every setting with its values, the first one is the default. */
const choices = {
  mode: ['system', 'light', 'dark'],
  theme: themes.map((theme) => theme.id) as ThemeId[],
  interfaceSize: ['normal', 'small', 'large'],
  font: ['sans', 'serif', 'mono'],
  textSize: ['normal', 'small', 'large', 'huge'],
  width: ['normal', 'narrow', 'wide', 'full'],
  spellcheck: [true, false],
  blockNumbers: [true, false],
  start: ['home', 'last'],
  newPages: ['top', 'current'],
  sidebar: [true, false],
  graphAlone: [true, false],
  graphMissing: [true, false],
  graphTags: [false, true],
  /** The person has seen the request for a star. */
  starAsked: [false, true],
} as const

export type Settings = { -readonly [K in keyof typeof choices]: (typeof choices)[K][number] } & {
  language: Language
  /** Shortcuts that differ from the usual ones, by the name of the action. */
  keys: Record<string, string>
}

const KEY = 'settings'
const browserLanguage: Language = navigator.language.startsWith('ru') ? 'ru' : 'en'

/** Takes only what this version knows: the rest may come from another one. */
function read(from: unknown): Settings {
  const given = (typeof from === 'object' && from !== null ? from : {}) as Record<string, unknown>
  const known = Object.entries(choices).map(([name, values]) => [
    name,
    (values as readonly unknown[]).includes(given[name]) ? given[name] : values[0],
  ])
  const language = typeof given.language === 'string' && given.language in languages ? given.language : browserLanguage
  const keys = Object.fromEntries(Object.entries(given.keys ?? {}).filter(([, value]) => isKeys(value)))
  return { ...Object.fromEntries(known), language, keys } as Settings
}

function saved(): unknown {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? 'null')
  } catch {
    return null
  }
}

const interfaceSizes = { small: '93.75%', normal: '100%', large: '112.5%' }
const textSizes = { small: '0.875rem', normal: '1rem', large: '1.125rem', huge: '1.3125rem' }
const widths = { narrow: '36rem', normal: '44rem', wide: '60rem', full: '100%' }
const fonts = { sans: 'var(--font-sans)', serif: "ui-serif, Georgia, 'Times New Roman', serif", mono: 'var(--font-mono)' }

let current = $state<Settings>(read(saved()))
const systemDark = new MediaQuery('(prefers-color-scheme: dark)')
let signedIn = false
let timer: ReturnType<typeof setTimeout> | undefined
show()

function show() {
  const root = document.documentElement
  root.dataset.theme = current.theme
  root.style.colorScheme = current.mode === 'system' ? '' : current.mode
  root.style.fontSize = interfaceSizes[current.interfaceSize]
  root.style.setProperty('--text-size', textSizes[current.textSize])
  root.style.setProperty('--text-width', widths[current.width])
  root.style.setProperty('--text-font', fonts[current.font])
  setLanguage(current.language)
}

function keep() {
  localStorage.setItem(KEY, JSON.stringify(current))
  show()
}

/** The browser keeps a copy, so that the next start looks right at once. */
export const settings = {
  get value(): Readonly<Settings> {
    return current
  },

  get dark(): boolean {
    return current.mode === 'system' ? systemDark.current : current.mode === 'dark'
  },

  /** The theme stays, only its light or dark side changes. */
  switchMode() {
    this.set({ mode: this.dark ? 'light' : 'dark' })
  },

  set(change: Partial<Settings>) {
    current = { ...current, ...change }
    keep()
    if (!signedIn) return
    clearTimeout(timer)
    timer = setTimeout(() => void this.flush(), 400)
  },

  /** The account wins over the browser: that is how settings follow a person to another device. */
  signIn(fromAccount: unknown) {
    signedIn = true
    if (!fromAccount) return
    current = read(fromAccount)
    keep()
  },

  /** Sends what has not been sent. A failure is not worth a message: the next change tries again. */
  async flush() {
    if (timer === undefined) return
    clearTimeout(timer)
    timer = undefined
    await account.saveSettings($state.snapshot(current)).catch((e) => console.warn('settings not saved', e))
  },
}

addEventListener('pagehide', () => void settings.flush())
