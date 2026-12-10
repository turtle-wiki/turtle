/*
 * What the Entry menu and the command palette both do to an Entry, and what
 * the person sees afterwards: the tree loaded again, a new Page opened, a
 * Page on the screen that went to the Trash given way to its Area.
 */
import { t } from './i18n.svelte'
import { navigation } from './navigation.svelte'
import type { Area, Entry, Kind, TemplateFor } from './operations.gen'
import { router } from './router.svelte'
import { areaAddress, pageAddress } from './routes'
import { setTemplate } from './templates'
import { reportFailure } from './toasts'
import { duplicateTitle } from './entryMenu'
import { call } from './ops'
import { createEntry, findEntry, renameEntry } from './tree'
import { moveToTrash } from './trash'
import { folding } from './ui.svelte'

async function showTree(areaId: string, failed: string) {
  try {
    await navigation.loadTree(areaId)
  } catch (caught) {
    reportFailure(caught, failed)
  }
}

/**
 * Creates a Page or Folder beneath `parent`, or at the top of the Area
 * without one, shows it in the tree, and opens it when it is a Page. A Page
 * starts from the Template `templateId` when one is given. Fails as the
 * operation does.
 */
export async function createAndShow(kind: Kind, area: Pick<Area, 'id'>, parent: Pick<Entry, 'id'> | undefined, title: string, templateId?: string) {
  const created = await createEntry(kind, { area_id: area.id, parent_id: parent?.id, title, template_id: templateId })
  // The new Entry is shown where it went.
  if (parent) folding.unfold(area.id, [parent.id])
  await showTree(area.id, t('common.tree_not_reloaded'))
  if (created.kind === 'page') router.navigate(pageAddress(created.id, created.title))
}

/** Makes a copy of a Page right after it, shows it in the tree and opens it. A failure is said in a toast. */
export async function duplicateAndShow(page: Pick<Entry, 'id' | 'title'>, area: Pick<Area, 'id'>) {
  let copy: Entry
  try {
    copy = await call('duplicate_page', { page_id: page.id, title: duplicateTitle(page.title) })
  } catch (caught) {
    reportFailure(caught, t('entry_menu.not_duplicated', { title: page.title }))
    return
  }
  await showTree(area.id, t('common.tree_not_reloaded'))
  router.navigate(pageAddress(copy.id, copy.title))
}

/** Renames a Page or Folder and shows the new title in the tree, and on the screen if it is open there. Fails as the operation does. */
export async function renameAndShow(entry: Entry, area: Pick<Area, 'id'>, title: string) {
  await renameEntry(entry, title)
  await showTree(area.id, t('common.tree_not_reloaded'))
}

/** Makes a Page a Template, or with null stops it being one, and shows the change in the tree. A failure is said in a toast. */
export async function markTemplate(page: Pick<Entry, 'id' | 'title'>, area: Pick<Area, 'id'>, template: TemplateFor | null) {
  try {
    await setTemplate(page.id, template)
  } catch (caught) {
    reportFailure(caught, t('templates.not_changed', { title: page.title }))
    return
  }
  await showTree(area.id, t('common.tree_not_reloaded'))
}

/** Moves an Entry to the Trash; a Page on the screen that went with it gives way to its Area. A failure is said in a toast. */
export async function trashAndLeave(entry: Entry, area: Area) {
  const route = router.route
  const onScreen = route.screen === 'page' && (route.id === entry.id || findEntry(entry.children, route.id) !== undefined)
  try {
    await moveToTrash(entry, area, () => showTree(area.id, t('entry_menu.area_tree_not_reloaded')))
  } catch (caught) {
    reportFailure(caught, t('entry_menu.not_trashed', { title: entry.title }))
    return
  }
  if (onScreen) router.navigate(areaAddress(area.id, area.name))
}
