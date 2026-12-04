/*
 * The words the Trash shows for what is in it, and moving an Entry there with
 * a toast that offers to undo it.
 */
import { toast } from 'svelte-sonner'
import { areaName } from './areaName'
import { t } from './i18n.svelte'
import { call } from './ops'
import type { Area, Author, Entry, TrashEntry } from './operations.gen'
import { authorName } from './versions'

/** How long a toast that offers to undo a deletion stays, in milliseconds: longer than others, to leave time to reach it. */
export const UNDO_DURATION = 10_000

/** How many days are left before something is removed for good. */
export function daysLeft(days: number): string {
  return days <= 1 ? t('trash.last_day') : t('trash.days_left', { days })
}

/** Who deleted something; Turtle no longer names them once they are gone. */
export function deletedBy(author: Author | null | undefined): string {
  return author ? t('trash.deleted_by', { name: authorName(author) }) : t('trash.deleted_by_someone')
}

/** Whether the days left are few enough to be marked. */
export function endsSoon(days: number): boolean {
  return days <= 3
}

/** Where a deleted Entry was, and where restoring puts it when that place is gone too. */
export function whereItWas(entry: Pick<TrashEntry, 'was_beneath' | 'restores_to_top'>, areaName: string): string {
  if (entry.was_beneath.length === 0) return t('trash.was_at_top', { area: areaName })
  const path = entry.was_beneath.join(' / ')
  return entry.restores_to_top ? t('trash.was_in_trashed', { path, area: areaName }) : t('trash.was_in', { path })
}

/**
 * Moves an Entry with everything beneath it to the Trash, then says so in a
 * toast whose Undo restores it to its place. `changed` runs after either, to
 * show the tree as it is now.
 */
export async function moveToTrash(entry: Entry, area: Area, changed: () => void | Promise<void>) {
  await call('move_to_trash', { id: entry.id })
  await changed()
  toast(t('trash.moved', { title: entry.title }), {
    description: entry.children.length > 0 ? t('trash.with_everything_beneath') : undefined,
    duration: UNDO_DURATION,
    action: {
      label: t('trash.undo'),
      onClick: async () => {
        try {
          await call('restore_from_trash', { id: entry.id })
          await changed()
        } catch {
          toast.error(t('trash.not_restored_here', { title: entry.title, area: areaName(area) }))
        }
      },
    },
  })
}
