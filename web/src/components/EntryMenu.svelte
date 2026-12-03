<script lang="ts">
  import { session } from '../lib/session.svelte'
  /*
   * The menu of an Entry, shared by the sidebar's tree and the Area screen:
   * a new Page or Folder beneath it, renaming it, moving it elsewhere, who has access to it,
   * importing Markdown or a Confluence space beneath it, copying its link, sharing it through a Share Link, exporting it as a PDF or as Markdown, and moving it to the Trash. What
   * it offers depends on the Role held on the Area (entryMenuItems). Creating
   * and renaming ask for the name in a dialog, then load the Area's tree
   * again, which both the sidebar and the Area screen show.
   */
  import { tick } from 'svelte'
  import { canManageAccess, copyLink, entryMenuItems, makesWorkspaceTemplates, type EntryMenuItem } from '../lib/entryMenu'
  import { mayShare } from '../lib/shareLinks'
  import { exportToFile } from '../lib/exporting'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { chooseZip, importConfluenceFromFile, importFromFile } from '../lib/importing'
  import { menuKeys, openMenu } from '../lib/menu'
  import { navigation } from '../lib/navigation.svelte'
  import type { Area, Entry, Kind } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { areaAddress, pageAddress } from '../lib/routes'
  import { reportFailure } from '../lib/toasts'
  import { createEntry, findEntry, renameEntry } from '../lib/tree'
  import { setTemplate, templatesFor } from '../lib/templates'
  import { moveToTrash } from '../lib/trash'
  import { collapsed } from '../lib/ui.svelte'
  import AccessDialog from './AccessDialog.svelte'
  import ConfluenceImportDialog from './ConfluenceImportDialog.svelte'
  import MoveDialog from './MoveDialog.svelte'
  import NameDialog from './NameDialog.svelte'
  import PdfExportDialog from './PdfExportDialog.svelte'
  import ShareDialog from './ShareDialog.svelte'

  const LABELS: Record<EntryMenuItem, MessageKey> = {
    'new-page': 'entry_menu.new_page',
    'new-folder': 'entry_menu.new_folder',
    rename: 'entry_menu.rename',
    move: 'entry_menu.move',
    'make-template': 'templates.make',
    'make-workspace-template': 'templates.make_workspace',
    'stop-template': 'templates.stop',
    access: 'entry_menu.access',
    'import-markdown': 'entry_menu.import_markdown',
    'import-confluence': 'entry_menu.import_confluence',
    'copy-link': 'entry_menu.copy_link',
    share: 'entry_menu.share',
    'export-pdf': 'entry_menu.export_pdf',
    'export-markdown': 'entry_menu.export_markdown',
    trash: 'entry_menu.trash',
  }

  const { onclose }: { /** Called when the menu closes, however it closes. */ onclose?: () => void } = $props()

  let menu: HTMLDivElement
  let dialog: NameDialog
  let moveDialog: MoveDialog
  let accessDialog: AccessDialog
  let shareDialog: ShareDialog
  /** The Entry the menu is open for, and the Area it is in. */
  let target = $state.raw<{ entry: Entry; area: Area } | null>(null)
  let pdfDialog: PdfExportDialog
  let confluenceDialog: ConfluenceImportDialog
  type DialogPurpose = Exclude<EntryMenuItem, 'make-template' | 'make-workspace-template' | 'stop-template' | 'move' | 'access' | 'share' | 'import-markdown' | 'import-confluence' | 'copy-link' | 'export-pdf' | 'export-markdown' | 'trash'>
  /** What the dialog asks for (its value is the Entry's title), what its button says, and what it creates. */
  const DIALOGS: Record<DialogPurpose, { label: MessageKey; action: MessageKey; kind?: Kind }> = {
    'new-page': { label: 'entry_menu.new_page_label', action: 'entry_menu.create_page', kind: 'page' },
    'new-folder': { label: 'entry_menu.new_folder_label', action: 'entry_menu.create_folder', kind: 'folder' },
    rename: { label: 'entry_menu.rename_label', action: 'common.rename' },
  }
  let dialogPurpose = $state<DialogPurpose>('new-page')
  const shownDialog = $derived(DIALOGS[dialogPurpose])

  /** Items are shown in groups with a line between them: changing it, passing it on, and the Trash. */
  const groupOf = (item: EntryMenuItem) =>
    item === 'trash' ? 2 : item === 'copy-link' || item === 'share' || item === 'export-pdf' || item === 'export-markdown' ? 1 : 0

  const items = $derived(
    target
      ? entryMenuItems(target.entry.kind, target.entry.role, {
          signedIn: !session.reader,
          managesAccess: canManageAccess(target.entry, target.area),
          shares: mayShare(target.area, !!session.demo),
          template: target.entry.template ?? null,
          workspaceTemplates: makesWorkspaceTemplates(session.member?.workspace_admin ?? false, target.area),
        })
      : [],
  )

  /** Opens the menu of an Entry beside `trigger`, with its first item focused. */
  export async function open(entry: Entry, area: Area, trigger: HTMLElement) {
    target = { entry, area }
    await tick()
    openMenu(menu, trigger)
  }

  function choose(item: EntryMenuItem) {
    menu.hidePopover()
    if (!target) return
    if (item === 'copy-link') {
      void copyLink(target.entry)
      return
    }
    if (item === 'export-pdf') {
      const { entry, area } = target
      void pdfDialog.open(area.id, entry.id, entry.title)
      return
    }
    if (item === 'export-markdown') {
      const { entry, area } = target
      void exportToFile({ area_id: area.id, entry_id: entry.id }, entry.title)
      return
    }
    if (item === 'import-markdown' || item === 'import-confluence') {
      void importBeneath(target.entry, target.area, item === 'import-confluence' ? 'confluence' : 'markdown')
      return
    }
    if (item === 'share') {
      shareDialog.open(target.area, target.entry)
      return
    }
    if (item === 'access') {
      accessDialog.open(target.entry, target.area)
      return
    }
    if (item === 'move') {
      moveDialog.open(target.entry, target.area)
      return
    }
    if (item === 'trash') {
      void trash(target.entry, target.area)
      return
    }
    if (item === 'make-template' || item === 'make-workspace-template' || item === 'stop-template') {
      void markTemplate(target.entry, target.area, item === 'make-template' ? 'area' : item === 'make-workspace-template' ? 'workspace' : null)
      return
    }
    void askForTitle(item, target.area)
  }

  /** Opens the dialog for a title; a new Page may start from one of the Templates its Area offers. */
  async function askForTitle(purpose: DialogPurpose, area: Area) {
    dialogPurpose = purpose
    const asked = target
    const templates = purpose === 'new-page' ? await templatesFor(area.id) : []
    // The menu may have been opened on another Entry meanwhile; its Templates would be the wrong ones.
    if (target !== asked || dialogPurpose !== purpose) return
    dialog.open(purpose === 'rename' && target ? target.entry.title : '', templates)
  }

  /** Makes a Page a Template, or stops it being one, and shows the change in the tree. */
  async function markTemplate(entry: Entry, area: Area, template: 'area' | 'workspace' | null) {
    try {
      await setTemplate(entry.id, template)
    } catch (caught) {
      reportFailure(caught, t('templates.not_changed', { title: entry.title }))
      return
    }
    try {
      await navigation.loadTree(area.id)
    } catch (caught) {
      reportFailure(caught, t('common.tree_not_reloaded'))
    }
  }

  async function submit(title: string, templateId?: string) {
    if (!target) return
    const { entry, area } = target
    const { kind } = shownDialog
    let created: Entry | null = null
    if (kind) created = await createEntry(kind, { area_id: area.id, parent_id: entry.id, title, template_id: templateId })
    else await renameEntry(entry, title)
    // The new Entry is shown where it went.
    if (created) collapsed.delete(entry.id)
    try {
      await navigation.loadTree(area.id)
    } catch (caught) {
      reportFailure(caught, t('common.tree_not_reloaded'))
    }
    if (created?.kind === 'page') router.navigate(pageAddress(created.id, created.title))
  }

  /** Imports a ZIP the person chooses beneath an Entry, of Markdown files or of a Confluence space, and shows it there. */
  async function importBeneath(entry: Entry, area: Area, from: 'markdown' | 'confluence') {
    const where = { area_id: area.id, parent_id: entry.id }
    let imported: boolean
    if (from === 'confluence') {
      const source = await confluenceDialog.ask(entry.title)
      imported = !!source && (await importConfluenceFromFile(where, source.file, entry.title, source.confluenceUrl))
    } else {
      const file = await chooseZip()
      imported = !!file && (await importFromFile(where, file, entry.title))
    }
    if (!imported) return
    collapsed.delete(entry.id)
    try {
      await navigation.loadTree(area.id)
    } catch (caught) {
      reportFailure(caught, t('entry_menu.import_tree_not_reloaded'))
    }
  }

  /** Moves an Entry to the Trash; a Page on the screen that went with it gives way to its Area. */
  async function trash(entry: Entry, area: Area) {
    const route = router.route
    const onScreen = route.screen === 'page' && (route.id === entry.id || findEntry(entry.children, route.id) !== undefined)
    try {
      await moveToTrash(entry, area, async () => {
        try {
          await navigation.loadTree(area.id)
        } catch (caught) {
          reportFailure(caught, t('entry_menu.area_tree_not_reloaded'))
        }
      })
    } catch (caught) {
      reportFailure(caught, t('entry_menu.not_trashed', { title: entry.title }))
      return
    }
    if (onScreen) router.navigate(areaAddress(area.id, area.name))
  }
</script>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={target ? t('entry_menu.actions_for', { title: target.entry.title }) : t('entry_menu.actions')}
  popover
  bind:this={menu}
  onkeydown={menuKeys}
  ontoggle={event => event.newState === 'closed' && onclose?.()}
>
  {#each items as item, index (item)}
    {#if index > 0 && groupOf(item) !== groupOf(items[index - 1])}
      <hr />
    {/if}
    <button type="button" class="menu-item" role="menuitem" onclick={() => choose(item)}>{t(LABELS[item])}</button>
  {/each}
</div>

<MoveDialog bind:this={moveDialog} />

<AccessDialog bind:this={accessDialog} />

<ShareDialog bind:this={shareDialog} />

<PdfExportDialog bind:this={pdfDialog} />

<ConfluenceImportDialog bind:this={confluenceDialog} />

<NameDialog bind:this={dialog} label={t(shownDialog.label, { title: target?.entry.title ?? '' })} action={t(shownDialog.action)} onsubmit={submit} />

<style>
  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: var(--width-menu-s);
  }

  .menu hr {
    height: var(--line);
    margin: var(--space-1) var(--space-2);
    border: 0;
    background: var(--color-line);
  }
</style>
