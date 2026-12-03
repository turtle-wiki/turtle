/*
 * Everything the editor can format, in one list, with the names and icons
 * the toolbar shows. Only what Markdown can express (ADR-0006), and only
 * what the editor's extensions support today.
 */
import type { Editor } from '@tiptap/core'
import type { IconName } from '../components/Icon.svelte'
import { CALLOUT_KINDS, CALLOUT_LABELS } from './callout'
import { t } from './i18n.svelte'

export type Format = {
  id: string
  /** In the language shown: a getter, so it follows a change of language. */
  readonly label: string
  icon: IconName
  /** Its keys, such as "Mod+B"; `shortcut()` writes them for this computer and language. */
  shortcut?: string
  /** Whether it applies where the cursor is. */
  active?: (editor: Editor) => boolean
  run: (editor: Editor) => void
}

const mac = typeof navigator !== 'undefined' && /Mac|iP(hone|ad)/.test(navigator.platform)

/**
 * A shortcut as this computer writes it, in the language shown: "⌘⌥2" on a
 * Mac, "Ctrl+Alt+2" elsewhere, which German writes "Strg+Alt+2".
 */
export function shortcut(combo: string): string {
  if (!mac) return combo.replace('Mod', t('format.key_ctrl')).replace('Shift', t('format.key_shift'))
  return combo.replace('Mod', '⌘').replace('Alt', '⌥').replace('Shift', '⇧').replaceAll('+', '')
}

/*
 * The labels are getters: the lists are made once, and a getter takes the
 * text from the catalogue each time it is shown.
 */

/** The kind of paragraph the cursor is in; exactly one applies at a time. */
export const STYLES: Format[] = [
  {
    id: 'text',
    get label() {
      return t('format.text')
    },
    icon: 'text',
    shortcut: 'Mod+Alt+0',
    active: e => e.isActive('paragraph'),
    run: e => e.chain().focus().setParagraph().run(),
  },
  ...([1, 2, 3] as const).map(level => ({
    id: `h${level}`,
    get label() {
      return t('format.heading', { level })
    },
    icon: `h${level}` as IconName,
    shortcut: `Mod+Alt+${level}`,
    active: (e: Editor) => e.isActive('heading', { level }),
    run: (e: Editor) => e.chain().focus().setHeading({ level }).run(),
  })),
]

/** Marks on the selected text. Link is not here: it needs an address first. */
export const MARKS: Format[] = [
  {
    id: 'bold',
    get label() {
      return t('format.bold')
    },
    icon: 'bold',
    shortcut: 'Mod+B',
    active: e => e.isActive('bold'),
    run: e => e.chain().focus().toggleBold().run(),
  },
  {
    id: 'italic',
    get label() {
      return t('format.italic')
    },
    icon: 'italic',
    shortcut: 'Mod+I',
    active: e => e.isActive('italic'),
    run: e => e.chain().focus().toggleItalic().run(),
  },
  {
    id: 'strike',
    get label() {
      return t('format.strike')
    },
    icon: 'strike',
    shortcut: 'Mod+Shift+S',
    active: e => e.isActive('strike'),
    run: e => e.chain().focus().toggleStrike().run(),
  },
  {
    id: 'code',
    get label() {
      return t('format.code')
    },
    icon: 'code',
    shortcut: 'Mod+E',
    active: e => e.isActive('code'),
    run: e => e.chain().focus().toggleCode().run(),
  },
]

export const LISTS: Format[] = [
  {
    id: 'bullets',
    get label() {
      return t('format.bulleted_list')
    },
    icon: 'bullets',
    shortcut: 'Mod+Shift+8',
    active: e => e.isActive('bulletList'),
    run: e => e.chain().focus().toggleBulletList().run(),
  },
  {
    id: 'numbers',
    get label() {
      return t('format.numbered_list')
    },
    icon: 'numbers',
    shortcut: 'Mod+Shift+7',
    active: e => e.isActive('orderedList'),
    run: e => e.chain().focus().toggleOrderedList().run(),
  },
  {
    id: 'tasks',
    get label() {
      return t('format.task_list')
    },
    icon: 'tasks',
    shortcut: 'Mod+Shift+9',
    active: e => e.isActive('taskList'),
    run: e => e.chain().focus().toggleTaskList().run(),
  },
]

/** The kinds of callout; the one the cursor is in applies, and choosing it again takes the callout away. */
export const CALLOUTS: Format[] = CALLOUT_KINDS.map(kind => ({
  id: `callout-${kind}`,
  get label() {
    return t(CALLOUT_LABELS[kind])
  },
  icon: 'callout',
  active: (e: Editor) => e.isActive('callout', { kind }),
  run: (e: Editor) => e.chain().focus().toggleCallout(kind).run(),
}))

export const BLOCKS: Format[] = [
  {
    id: 'quote',
    get label() {
      return t('format.quote')
    },
    icon: 'quote',
    shortcut: 'Mod+Shift+B',
    active: e => e.isActive('blockquote'),
    run: e => e.chain().focus().toggleBlockquote().run(),
  },
  {
    id: 'codeblock',
    get label() {
      return t('format.code_block')
    },
    icon: 'codeblock',
    shortcut: 'Mod+Alt+C',
    active: e => e.isActive('codeBlock'),
    run: e => e.chain().focus().toggleCodeBlock().run(),
  },
  {
    id: 'rule',
    get label() {
      return t('format.divider')
    },
    icon: 'rule',
    run: e => e.chain().focus().setHorizontalRule().run(),
  },
]
