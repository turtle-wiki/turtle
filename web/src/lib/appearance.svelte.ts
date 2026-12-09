/*
 * Light, dark, or as the system: the person's choice of appearance. It is
 * kept in this browser, not in the Workspace, and shows as data-appearance
 * on <html>, where tokens.css sets color-scheme from it. public/appearance.js,
 * which index.html loads in its head, applies the kept choice before the
 * first paint with the same key and attribute.
 */

import type { MessageKey } from './i18n.svelte'

export type Appearance = 'system' | 'light' | 'dark'

/** The choices, in the order they are offered. */
export const APPEARANCES: { value: Appearance; label: MessageKey }[] = [
  { value: 'system', label: 'appearance.system' },
  { value: 'light', label: 'appearance.light' },
  { value: 'dark', label: 'appearance.dark' },
]

const KEY = 'turtle-appearance'

function kept(): Appearance {
  try {
    const value = localStorage.getItem(KEY)
    if (value === 'light' || value === 'dark') return value
  } catch {
    // Without storage nothing was kept.
  }
  return 'system'
}

export const appearance = $state({ choice: kept() })

/** Makes a choice of appearance, at once and for the next visit. */
export function chooseAppearance(choice: Appearance) {
  appearance.choice = choice
  try {
    if (choice === 'system') localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, choice)
  } catch {
    // It still holds while the page is open.
  }
  const root = document.documentElement
  if (choice === 'system') delete root.dataset.appearance
  else root.dataset.appearance = choice
}
