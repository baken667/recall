export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.userAgent)

const names: Record<string, [mac: string, other: string]> = {
  mod: ['⌘', 'Ctrl'],
  ctrl: ['⌃', 'Ctrl'],
  shift: ['⇧', 'Shift'],
  alt: ['⌥', 'Alt'],
  enter: ['↵', 'Enter'],
  tab: ['⇥', 'Tab'],
  up: ['↑', '↑'],
  down: ['↓', '↓'],
  left: ['←', '←'],
  right: ['→', '→'],
  backspace: ['⌫', 'Backspace'],
  delete: ['⌦', 'Delete'],
}

/** `mod+shift+x` as it is written on the keyboard of this computer. */
export const keyNames = (keys: string): string[] =>
  keys.split('+').map((key) => names[key]?.[isMac ? 0 : 1] ?? key.toUpperCase())
