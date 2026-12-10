/*
 * Renaming an open Page by typing over its title. It goes through the same
 * operation as Rename in the Entry menu and is followed the same way: the
 * tree is loaded again, so the sidebar, the breadcrumb and the address show
 * the new title.
 */
import { t } from './i18n.svelte'
import { navigation } from './navigation.svelte'
import { call } from './ops'
import type { Area, Page } from './operations.gen'
import { reportFailure } from './toasts'

/**
 * What a title typed over a Page's title came to: refused as empty, the same
 * as before so nothing was sent, renamed to the title Turtle kept, or failed,
 * with the reason already said in a toast.
 */
export type TitleChange = { kind: 'empty' } | { kind: 'unchanged' } | { kind: 'renamed'; title: string } | { kind: 'failed' }

/** Renames `page`, whose title was `before`, to what was `typed`, as `TitleChange` says. */
export async function renameByTitle(page: Pick<Page, 'id'> & { area: Pick<Area, 'id'> }, before: string, typed: string): Promise<TitleChange> {
  const title = typed.trim()
  if (!title) return { kind: 'empty' }
  if (title === before) return { kind: 'unchanged' }
  let renamed: string
  try {
    renamed = (await call('rename_page', { id: page.id, title })).title
  } catch (caught) {
    reportFailure(caught, t('page_view.not_renamed'))
    return { kind: 'failed' }
  }
  await navigation.reloadTrees([page.area.id])
  return { kind: 'renamed', title: renamed }
}
