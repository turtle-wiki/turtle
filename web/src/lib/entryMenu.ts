/*
 * What the Entry menu offers, in the sidebar and on the Area screen. Each
 * item is one operation, except copying a link, which needs none.
 */
import { toast } from 'svelte-sonner'
import { t } from './i18n.svelte'
import type { Area, Entry, Kind, Role, TemplateFor } from './operations.gen'
import { pageAddress } from './routes'

export type EntryMenuItem =
  | 'new-page'
  | 'new-folder'
  | 'rename'
  | 'duplicate'
  | 'move'
  | 'make-template'
  | 'make-workspace-template'
  | 'stop-template'
  | 'access'
  | 'import-markdown'
  | 'import-confluence'
  | 'copy-link'
  | 'share'
  | 'export-pdf'
  | 'export-markdown'
  | 'trash'

/**
 * The items of the menu of an Entry, in order, for someone holding `role` on
 * its Area. Changing it, moving it and importing beneath it included, needs Write. Only Pages are
 * duplicated, and only they have an address, so only they offer a link. Anyone who sees it may export it,
 * as a PDF first, and as Markdown when `signedIn`: someone reading a Public
 * Turtle without an account gets the PDF alone. Its Grants are offered when
 * `managesAccess` (see canManageAccess), and a Share Link when `shares`
 * (see mayShare). A Page is made a Template, or stops being one, as
 * templateItems says. Moving to the Trash comes last, apart from the rest.
 */
export function entryMenuItems(
  kind: Kind,
  role: Role,
  {
    signedIn = true,
    managesAccess = false,
    shares = false,
    template = null,
    workspaceTemplates = false,
  }: { signedIn?: boolean; managesAccess?: boolean; shares?: boolean; template?: TemplateFor | null; workspaceTemplates?: boolean } = {},
): EntryMenuItem[] {
  const changing: EntryMenuItem[] =
    role === 'read' ? [] : ['new-page', 'new-folder', 'rename', ...(kind === 'page' ? (['duplicate'] as const) : []), 'move', 'import-markdown', 'import-confluence']
  if (kind === 'page' && role !== 'read') changing.push(...templateItems(template, workspaceTemplates))
  if (managesAccess) changing.push('access')
  const link: EntryMenuItem[] = kind === 'page' ? ['copy-link'] : []
  if (shares) link.push('share')
  const exports: EntryMenuItem[] = signedIn ? ['export-pdf', 'export-markdown'] : ['export-pdf']
  return [...changing, ...link, ...exports, ...(role === 'read' ? [] : (['trash'] as const))]
}

/**
 * How a Page someone may change is made a Template or stops being one, by
 * what it is now. Whoever may make Templates of the whole Workspace
 * (`workspaceTemplates`: a Workspace Admin, outside a Personal Area) also
 * turns one into a Template of its Area only, and is the only one who
 * changes a Template of the whole Workspace at all.
 */
export function templateItems(template: TemplateFor | null, workspaceTemplates: boolean): EntryMenuItem[] {
  if (template === 'workspace') return workspaceTemplates ? ['make-template', 'stop-template'] : []
  const forArea: EntryMenuItem = template === 'area' ? 'stop-template' : 'make-template'
  return workspaceTemplates ? [forArea, 'make-workspace-template'] : [forArea]
}

/** The longest title a Page may have, as the server holds it. */
const MAX_TITLE_LENGTH = 200

/**
 * The title of a copy of a Page: its own with the mark of a copy, in the
 * person's language, its own shortened as far as it must be to fit.
 */
export function duplicateTitle(title: string): string {
  const room = MAX_TITLE_LENGTH - [...t('entry_menu.duplicate_title', { title: '' })].length
  return t('entry_menu.duplicate_title', { title: [...title].slice(0, room).join('').trimEnd() })
}

/** Whether someone may make Templates of the whole Workspace from Pages of an Area: a Workspace Admin, outside a Personal Area. */
export function makesWorkspaceTemplates(workspaceAdmin: boolean, area: Pick<Area, 'personal'>): boolean {
  return workspaceAdmin && !area.personal
}

/**
 * Puts the full address of a Page on the clipboard and confirms it in a
 * toast. The clipboard is missing outside secure origins and may be refused,
 * and then the toast shows the address to copy by hand.
 */
export async function copyLink(
  page: { id: string; title: string },
  origin: string = location.origin,
  clipboard: Pick<Clipboard, 'writeText'> | undefined = navigator.clipboard,
) {
  const address = origin + pageAddress(page.id, page.title)
  const failed = () => toast(t('entry_menu.link_not_copied'), { description: address })
  if (!clipboard) return failed()
  try {
    await clipboard.writeText(address)
    toast(t('entry_menu.link_copied'), { description: page.title })
  } catch {
    failed()
  }
}

/** Whether someone is Admin of a whole Area that has Grants: one they reach only parts of, or their Personal Area, has none to give. */
export function isAdminOfArea(area: Pick<Area, 'role' | 'partial' | 'personal'>): boolean {
  return area.role === 'admin' && !area.partial && !area.personal
}

/**
 * Whether someone may open the Grants of an Entry: an Admin of its Area, who
 * breaks or restores its Inheritance, or the Admin of an Entry that already
 * has Grants of its own.
 */
export function canManageAccess(entry: Pick<Entry, 'role' | 'own_grants'>, area: Pick<Area, 'role' | 'partial' | 'personal'>): boolean {
  return isAdminOfArea(area) || (entry.role === 'admin' && entry.own_grants)
}
