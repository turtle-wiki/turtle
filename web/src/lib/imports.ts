/*
 * The imports into an Area, kept so they can be looked at and undone.
 * Undoing moves what an import created to the Trash, after asking.
 */
import { toast } from 'svelte-sonner'
import { ask } from './confirm.svelte'
import { t } from './i18n.svelte'
import type { Author, ImportRecord } from './operations.gen'
import { call } from './ops'
import { reportFailure } from './toasts'

/** The imports into an Area, newest first. */
export async function importsOf(areaId: string): Promise<ImportRecord[]> {
  return (await call('list_imports', { area_id: areaId })).imports
}

/** The label a report Page's address is given; the ID alone finds the Page. */
export function reportLabel(): string {
  return t('imports.report_label')
}

/** A number of Pages and Folders, in words: "1 Page or Folder", "12 Pages and Folders". */
export function pagesAndFolders(count: number): string {
  return t('imports.pages_and_folders', { count })
}

/** Who started an import, as people read it; empty once they no longer exist. */
export function startedBy(author: Author | null | undefined): string {
  if (!author) return ''
  return author.kind === 'agent_for_member'
    ? t('imports.started_by_agent', { agent: author.name, member: author.member_name })
    : author.name
}

/**
 * Undoes an import once the person confirms, and tells in a toast what
 * went to the Trash. Returns whether it was undone, so the tree is loaded
 * again.
 */
export async function undoImport(record: ImportRecord): Promise<boolean> {
  const yes = await ask({
    title: t('imports.undo_title', { source: record.source }),
    message: t('imports.undo_message', { count: record.created_count }),
    action: t('imports.undo_action'),
    destructive: true,
  })
  if (!yes) return false
  let undone
  try {
    undone = await call('undo_import', { import_id: record.id })
  } catch (caught) {
    reportFailure(caught, t('imports.undo_failed'))
    return false
  }
  const lines = [t('imports.trashed', { count: undone.trashed })]
  if (undone.taken_along.length > 0) {
    lines.push(t('imports.taken_along', { names: undone.taken_along.join(', ') }))
  }
  toast(t('imports.undone', { source: record.source }), { description: lines.join('\n') })
  return true
}
