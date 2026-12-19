import type { HTMLButtonAttributes } from 'svelte/elements'

export interface ButtonProps extends Omit<HTMLButtonAttributes, 'onclick'> {
  /** `main` is for the one action a screen is about, `dangerMain` for the same when it destroys. */
  variant?: 'quiet' | 'soft' | 'main' | 'danger' | 'dangerMain'
  size?: 'normal' | 'icon'
  /** Makes it a link that looks like a button. */
  href?: string
  target?: string
  rel?: string
  onclick?: (event: MouseEvent) => void
}
