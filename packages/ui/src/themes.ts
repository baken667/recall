/** Colors are in theme.css. Names are the names of palettes and are not translated. */
export const themes = [
  { id: 'recall', name: 'Recall' },
  { id: 'ayu', name: 'Ayu' },
  { id: 'catppuccin', name: 'Catppuccin' },
  { id: 'gruvbox', name: 'Gruvbox' },
  { id: 'nord', name: 'Nord' },
  { id: 'rose-pine', name: 'Rosé Pine' },
] as const

export type ThemeId = (typeof themes)[number]['id']
