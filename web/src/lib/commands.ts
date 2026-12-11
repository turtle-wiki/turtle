/*
 * The commands of the command palette: what each one is, where it is offered,
 * how what is typed after the `>` finds one, and which come first. Each
 * command runs exactly one operation that MCP exposes too, so whatever an
 * Agent can do from there, a person can do from the keyboard, or opens a
 * settings screen, which runs none. Running them
 * is the palette's (palette.svelte.ts); this module decides only what is listed.
 */
import { makesWorkspaceTemplates, templateItems } from './entryMenu'
import type { MessageKey } from './i18n.svelte'
import type { Area, Entry, Member } from './operations.gen'
import type { OperationName } from './ops'

export type CommandId =
  | 'new-page'
  | 'new-page-from-template'
  | 'new-folder'
  | 'rename'
  | 'duplicate'
  | 'move'
  | 'make-template'
  | 'make-workspace-template'
  | 'stop-template'
  | 'add-tag'
  | 'comment'
  | 'resolve-thread'
  | 'export-markdown'
  | 'export-pdf'
  | 'copy-markdown'
  | 'trash'
  | 'new-page-at-top'
  | 'new-page-at-top-from-template'
  | 'new-folder-at-top'
  | 'rename-area'
  | 'export-area-markdown'
  | 'area-settings'
  | 'new-area'
  | 'new-quick-note'
  | 'change-language'
  | 'invite-member'
  | 'create-group'

/** What a command concerns: the open Page, the Area being looked at, or the whole Workspace. */
export type Scope = 'page' | 'area' | 'workspace'

export type Command = {
  id: CommandId
  scope: Scope
  /** The operation it runs; none when it opens a screen. */
  operation?: OperationName
  /** The screen it opens instead of running an operation. */
  opens?: 'area-settings'
  /** Its name, the one the menus give the same action where they have it. */
  name: MessageKey
}

/**
 * Every command, in the order they are listed when nothing is typed: what
 * concerns the open Page before the Area before the Workspace, and within the
 * Page the order of its menu, the Trash last.
 */
export const COMMANDS: readonly Command[] = [
  { id: 'new-page', scope: 'page', operation: 'create_page', name: 'entry_menu.new_page' },
  { id: 'new-page-from-template', scope: 'page', operation: 'create_page', name: 'command_palette.new_page_from_template' },
  { id: 'new-folder', scope: 'page', operation: 'create_folder', name: 'entry_menu.new_folder' },
  { id: 'rename', scope: 'page', operation: 'rename_page', name: 'entry_menu.rename' },
  { id: 'duplicate', scope: 'page', operation: 'duplicate_page', name: 'entry_menu.duplicate' },
  { id: 'move', scope: 'page', operation: 'move_entry', name: 'entry_menu.move' },
  { id: 'make-template', scope: 'page', operation: 'set_template', name: 'templates.make' },
  { id: 'make-workspace-template', scope: 'page', operation: 'set_template', name: 'templates.make_workspace' },
  { id: 'stop-template', scope: 'page', operation: 'set_template', name: 'templates.stop' },
  { id: 'add-tag', scope: 'page', operation: 'add_tag', name: 'command_palette.add_tag' },
  { id: 'comment', scope: 'page', operation: 'add_comment', name: 'command_palette.comment' },
  { id: 'resolve-thread', scope: 'page', operation: 'resolve_thread', name: 'command_palette.resolve_thread' },
  { id: 'export-markdown', scope: 'page', operation: 'export', name: 'entry_menu.export_markdown' },
  { id: 'export-pdf', scope: 'page', operation: 'export_pdf', name: 'entry_menu.export_pdf' },
  { id: 'copy-markdown', scope: 'page', operation: 'get_page_markdown', name: 'copy_page_menu.copy_markdown' },
  { id: 'trash', scope: 'page', operation: 'move_to_trash', name: 'entry_menu.trash' },
  { id: 'new-page-at-top', scope: 'area', operation: 'create_page', name: 'command_palette.new_page_at_top' },
  {
    id: 'new-page-at-top-from-template',
    scope: 'area',
    operation: 'create_page',
    name: 'command_palette.new_page_at_top_from_template',
  },
  { id: 'new-folder-at-top', scope: 'area', operation: 'create_folder', name: 'command_palette.new_folder_at_top' },
  { id: 'rename-area', scope: 'area', operation: 'rename_area', name: 'entry_menu.rename' },
  { id: 'export-area-markdown', scope: 'area', operation: 'export', name: 'area_screen.export_markdown' },
  { id: 'area-settings', scope: 'area', opens: 'area-settings', name: 'area_settings.title' },
  { id: 'new-area', scope: 'workspace', operation: 'create_area', name: 'sidebar.new_area' },
  { id: 'new-quick-note', scope: 'workspace', operation: 'create_quick_note', name: 'command_palette.new_quick_note' },
  { id: 'change-language', scope: 'workspace', operation: 'set_language', name: 'command_palette.change_language' },
  { id: 'invite-member', scope: 'workspace', operation: 'invite_member', name: 'members_screen.invite_heading' },
  { id: 'create-group', scope: 'workspace', operation: 'create_group', name: 'groups_screen.create' },
]

/** Where the person is and who they are, as far as it decides which commands they may run. */
export type Here = {
  /** Who is signed in; nobody when reading a Public Turtle without an account. */
  member: Pick<Member, 'guest' | 'workspace_admin'> | null
  /** The Area being looked at, or the one the open Page is in. */
  area?: Pick<Area, 'role' | 'personal'> & Partial<Pick<Area, 'partial'>>
  /** The open Page, as its Area's tree has it, with the Role held on it and whether it is a Template. */
  page?: Pick<Entry, 'role'> & Partial<Pick<Entry, 'template'>>
}

/**
 * The commands the person may run where they are, by the rules the menus
 * follow (entryMenu.ts and what the screens check): changing the open Page
 * needs Write on it, and so does creating at the top of an Area; a Page is
 * made a Template, or stops being one, as its menu offers it (templateItems);
 * anyone signed in who reads a Page comments on it, and the Threads they may
 * resolve are told when they ask; renaming an
 * Area needs its Admin, and a Personal Area is never renamed; its settings
 * open for an Admin of the whole Area, a Personal Area's Member too; a Guest
 * creates no Area and has no Personal Area for a Quick Note; inviting and
 * Groups are for a Workspace Admin. Someone without an account gets none.
 * The server still decides; this only leaves out what it would refuse.
 */
export function availableCommands(here: Here): Command[] {
  const { member } = here
  if (!member) return []
  return COMMANDS.filter(command => offered(command.id, member, here))
}

function offered(id: CommandId, member: NonNullable<Here['member']>, { area, page }: Here): boolean {
  switch (id) {
    case 'new-page':
    case 'new-page-from-template':
    case 'new-folder':
    case 'rename':
    case 'duplicate':
    case 'move':
    case 'add-tag':
    case 'trash':
      return page !== undefined && page.role !== 'read'
    case 'make-template':
    case 'make-workspace-template':
    case 'stop-template':
      return (
        page !== undefined &&
        area !== undefined &&
        page.role !== 'read' &&
        templateItems(page.template ?? null, makesWorkspaceTemplates(member.workspace_admin, area)).includes(id)
      )
    case 'comment':
    case 'resolve-thread':
    case 'export-markdown':
    case 'export-pdf':
    case 'copy-markdown':
      return page !== undefined
    case 'new-page-at-top':
    case 'new-page-at-top-from-template':
    case 'new-folder-at-top':
      return area !== undefined && area.role !== 'read'
    case 'rename-area':
      return area !== undefined && area.role === 'admin' && !area.personal
    case 'export-area-markdown':
      return area !== undefined
    case 'area-settings':
      return area !== undefined && area.role === 'admin' && !area.partial
    case 'new-area':
    case 'new-quick-note':
      return !member.guest
    case 'change-language':
      return true
    case 'invite-member':
    case 'create-group':
      return member.workspace_admin
  }
}

/** What is typed after a leading `>`, which lists commands; `null` when the field finds Pages. */
export function commandFilter(query: string): string | null {
  return query.startsWith('>') ? query.slice(1) : null
}

/** Whether a name holds every word typed, anywhere in it, whatever their case. */
export function matches(name: string, typed: string): boolean {
  const haystack = name.toLocaleLowerCase()
  return typed
    .toLocaleLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every(word => haystack.includes(word))
}

/** How many of the commands run last come first. */
export const RECENT_SHOWN = 5

/** How many commands run last are remembered: more than are shown, since some are not available everywhere. */
const RECENT_KEPT = 20

/**
 * The commands to list, of those available: with nothing typed, the ones run
 * last first, at most RECENT_SHOWN, then the rest in their fixed order;
 * otherwise those whose name, as `nameOf` gives it, holds every word typed.
 */
export function listCommands(
  available: readonly Command[],
  typed: string,
  nameOf: (command: Command) => string,
  recent: readonly CommandId[],
): { recent: Command[]; rest: Command[] } {
  if (typed.trim()) return { recent: [], rest: available.filter(command => matches(nameOf(command), typed)) }
  const first = recent
    .map(id => available.find(command => command.id === id))
    .filter(command => command !== undefined)
    .slice(0, RECENT_SHOWN)
  return { recent: first, rest: available.filter(command => !first.includes(command)) }
}

/** The commands run last, the newest first, once `ran` has run. */
export function rememberRun(recent: readonly CommandId[], ran: CommandId): CommandId[] {
  return [ran, ...recent.filter(id => id !== ran)].slice(0, RECENT_KEPT)
}

/** The commands run last as stored in the browser; what is no command (any longer) is dropped. */
export function readRecent(stored: string | null): CommandId[] {
  let parsed: unknown
  try {
    parsed = JSON.parse(stored ?? '[]')
  } catch {
    return []
  }
  if (!Array.isArray(parsed)) return []
  return parsed.filter((id): id is CommandId => COMMANDS.some(command => command.id === id)).slice(0, RECENT_KEPT)
}
