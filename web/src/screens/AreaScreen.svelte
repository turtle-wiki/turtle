<script lang="ts">
  import { session } from '../lib/session.svelte'
  import { areaName } from '../lib/areaName'
  /*
   * An Area on its own: its name, the Role the person holds there, and its
   * top-level Entries, each with the Entry menu. An empty Area offers the one
   * thing to do there, creating the first Page, to whoever may write.
   */
  import { untrack } from 'svelte'
  import AreaMark from '../components/AreaMark.svelte'
  import EntryMenu from '../components/EntryMenu.svelte'
  import EntryMenuButton, { openFromRow } from '../components/EntryMenuButton.svelte'
  import AreaShareLinks from '../components/AreaShareLinks.svelte'
  import Grants from '../components/Grants.svelte'
  import ShareDialog from '../components/ShareDialog.svelte'
  import Icon from '../components/Icon.svelte'
  import OwnGrantsMark from '../components/OwnGrantsMark.svelte'
  import TemplateMark from '../components/TemplateMark.svelte'
  import NameDialog from '../components/NameDialog.svelte'
  import DefaultTemplateDialog from '../components/DefaultTemplateDialog.svelte'
  import ConfluenceImportDialog from '../components/ConfluenceImportDialog.svelte'
  import ImportsDialog from '../components/ImportsDialog.svelte'
  import MarkdownExportDialog from '../components/MarkdownExportDialog.svelte'
  import PdfExportDialog from '../components/PdfExportDialog.svelte'
  import { toast } from 'svelte-sonner'
  import { menuKeys, openMenu } from '../lib/menu'
  import { entryMenuItems } from '../lib/entryMenu'
  import { mayShare } from '../lib/shareLinks'
  import { navigation } from '../lib/navigation.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Area, Entry, Role } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { areaAddress, pageAddress } from '../lib/routes'
  import { ask } from '../lib/confirm.svelte'
  import { chooseZip, importConfluenceFromFile, importFromFile } from '../lib/importing'
  import { reportFailure } from '../lib/toasts'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { UNDO_DURATION } from '../lib/trash'
  import { createEntry } from '../lib/tree'
  import { templatesFor } from '../lib/templates'
  import { collapsed, ui } from '../lib/ui.svelte'
  import NotFoundScreen from './NotFoundScreen.svelte'

  const ROLE_SENTENCES: Record<Role, MessageKey> = {
    read: 'area_screen.role_read',
    write: 'area_screen.role_write',
    admin: 'area_screen.role_admin',
  }

  // The screen is created anew for every Area, so the ID never changes underneath it.
  const props: { id: string } = $props()
  const id = untrack(() => props.id)

  let area = $state.raw<Area | null>(null)
  /** Set when the Area does not exist or the caller may not read it; the two look the same. */
  let missing = $state(false)
  let loadFailed = $state(false)

  /** The top of the tree, in order: the same one the sidebar shows. */
  const entries = $derived(navigation.tree(id) ?? null)
  const writable = $derived(area !== null && area.role !== 'read')
  const shares = $derived(area !== null && mayShare(area, !!session.demo))

  // The sidebar shows the tree of the Area that is on the screen.
  ui.openArea = id

  async function fetchTree() {
    area = (await navigation.loadTree(id)).area
  }

  fetchTree().catch(caught => {
    if (caught instanceof OperationError && caught.kind === 'not_found') missing = true
    else loadFailed = true
  })

  /** Loads the tree again after something in it changed. The change itself already happened. */
  async function reload() {
    try {
      await fetchTree()
    } catch (caught) {
      // Access may have been lost in the meantime; that looks like any other missing Area.
      if (caught instanceof OperationError && caught.kind === 'not_found') missing = true
      else toast.error(t('common.tree_not_reloaded'))
    }
  }

  /** A Grant changed, and with it perhaps which Areas the person can read and what they may do there. */
  async function rolesChanged() {
    await Promise.all([reload(), navigation.refreshAreas()])
  }

  $effect(() => {
    if (area) document.title = t('document.title', { screen: areaName(area) })
  })

  /**
   * The name the list of Areas last gave this Area. When it changes, the Area
   * was renamed elsewhere, as from the command palette, and the screen follows.
   * A list loaded before the Area is no newer than it, so its name is not taken.
   */
  let nameInList: string | undefined
  $effect(() => {
    const name = navigation.areas?.find(listed => listed.id === id)?.name
    untrack(() => {
      if (area && name !== undefined && nameInList !== undefined && name !== nameInList && name !== area.name) {
        area = { ...area, name }
      }
      nameInList = name
    })
  })

  $effect(() => {
    if (!area) return
    // An address with an outdated or missing name is corrected in place (ADR-0007).
    const address = areaAddress(area.id, area.name)
    if (location.pathname !== address) router.replace(address)
  })

  let renameDialog = $state<NameDialog>()
  let pdfDialog = $state<PdfExportDialog>()
  let markdownDialog = $state<MarkdownExportDialog>()
  let shareDialog = $state<ShareDialog>()
  let importsDialog = $state<ImportsDialog>()
  let confluenceDialog = $state<ConfluenceImportDialog>()
  let moreMenu = $state() as HTMLDivElement
  let newPageDialog = $state<NameDialog>()
  let defaultTemplateDialog = $state<DefaultTemplateDialog>()
  let menu = $state<EntryMenu>()
  /** The Entry whose menu is open, so its row stays marked. */
  let menuFor = $state<string | null>(null)

  async function rename(name: string) {
    area = await call('rename_area', { id, name })
    void navigation.refreshAreas()
  }

  /*
   * Deleting takes the Area out of everyone's reach, the Admin's too, so the
   * toast's Undo is their only way back; afterwards a Workspace Admin
   * restores it from the settings.
   */
  async function deleteArea() {
    if (!area) return
    const { name } = area
    const yes = await ask({
      title: t('area_screen.delete_title', { name }),
      message: t('area_screen.delete_message', { name }),
      action: t('area_screen.delete_action'),
      destructive: true,
    })
    if (!yes) return
    try {
      await call('delete_area', { id })
    } catch (caught) {
      reportFailure(caught, t('area_screen.delete_failed', { name }))
      return
    }
    await navigation.refreshAreas()
    router.navigate('/')
    toast(t('area_screen.deleted', { name }), {
      duration: UNDO_DURATION,
      action: {
        label: t('area_screen.undo'),
        onClick: async () => {
          try {
            const restored = await call('restore_area', { id })
            await navigation.refreshAreas()
            router.navigate(areaAddress(restored.id, restored.name))
          } catch (caught) {
            reportFailure(caught, t('area_screen.restore_failed', { name }))
          }
        },
      },
    })
  }

  /** Closes the menu before what was picked there opens a dialog of its own. */
  function fromMenu(picked: () => unknown) {
    moreMenu.hidePopover()
    void picked()
  }

  /** Asks for the title of a new Page, and for a Template to start from when the Area offers any. */
  async function askForNewPage() {
    newPageDialog?.open('', await templatesFor(id))
  }

  /* A new Page lands at the top of the Area. */
  async function createPage(title: string, templateId?: string) {
    const page = await createEntry('page', { area_id: id, title, template_id: templateId })
    await reload()
    if (navigation.tree(id)) navigation.loadTree(id).catch(() => {})
    router.navigate(pageAddress(page.id, page.title))
  }

  /** Imports a ZIP of Markdown files the person chooses at the top of the Area. */
  async function importIntoArea() {
    if (!area) return
    const file = await chooseZip()
    if (file && (await importFromFile({ area_id: id }, file, areaName(area)))) await reload()
  }

  /** Imports a Confluence space at the top of the Area, from what the person gives in the dialog. */
  async function importConfluenceIntoArea() {
    if (!area) return
    const source = await confluenceDialog?.ask(areaName(area))
    if (source && (await importConfluenceFromFile({ area_id: id }, source.file, areaName(area), source.confluenceUrl))) await reload()
  }

  /** A Folder has no screen of its own: it opens in the sidebar's tree. */
  function openFolder(entry: Entry) {
    ui.openArea = id
    collapsed.delete(entry.id)
  }

  async function showMenu(entry: Entry, trigger: HTMLElement) {
    if (!area) return
    menuFor = entry.id
    await menu?.open(entry, area, trigger)
  }

</script>

{#if missing}
  <NotFoundScreen />
{:else}
  <main>
    {#if loadFailed}
      <p class="sub">{t('area_screen.load_failed')}</p>
    {:else if area}
      <div class="head">
        <div class="name">
          <AreaMark {area} large />
          <h1>{areaName(area)}</h1>
        </div>
        <div class="actions">
          {#if writable}
            <button type="button" class="btn primary" onclick={askForNewPage}>
              <Icon name="plus" size={14} /> {t('area_screen.new_page')}
            </button>
          {/if}
          <button
            type="button"
            class="btn icon-only"
            title={t('area_screen.more')}
            aria-label={t('area_screen.more_for', { name: areaName(area) })}
            aria-haspopup="menu"
            onclick={event => openMenu(moreMenu, event.currentTarget)}
          >
            <Icon name="more" size={16} />
          </button>
          <div class="menu" role="menu" tabindex="-1" aria-label={t('area_screen.more_for', { name: areaName(area) })} popover bind:this={moreMenu} onkeydown={menuKeys}>
            <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => area && pdfDialog?.open(id, undefined, area.name))}>
              {t('area_screen.export_pdf')}
            </button>
            {#if !session.reader}
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => area && markdownDialog?.open(id, undefined, area.name))}>
                {t('area_screen.export_markdown')}
              </button>
            {/if}
            {#if writable}
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(importIntoArea)}>{t('area_screen.import_markdown')}</button>
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(importConfluenceIntoArea)}>
                {t('area_screen.import_confluence')}
              </button>
            {/if}
            {#if !session.reader}
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => area && importsDialog?.open(area))}>{t('area_screen.imports')}</button>
            {/if}
            {#if shares}
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => area && shareDialog?.open(area))}>{t('area_screen.share')}</button>
            {/if}
            {#if area.role === 'admin'}
              <!-- Also in a Personal Area, whose Member is its Admin. -->
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => area && defaultTemplateDialog?.open(area))}>
                {t('area_screen.default_template')}
              </button>
            {/if}
            {#if area.role === 'admin' && !area.personal}
              <hr />
              <button type="button" class="menu-item" role="menuitem" onclick={() => fromMenu(() => renameDialog?.open(area?.name))}>{t('common.rename')}</button>
              <button type="button" class="menu-item destructive" role="menuitem" onclick={() => fromMenu(deleteArea)}>{t('area_screen.delete_menu')}</button>
            {/if}
          </div>
        </div>
      </div>
      {#if area.personal}
        <p class="sub">{t('area_screen.personal')}</p>
      {:else if session.reader}
        <p class="sub">{t('area_screen.reader')}</p>
      {:else}
        <p class="sub">{t(area.partial ? 'area_screen.partial' : ROLE_SENTENCES[area.role])}</p>
      {/if}

      {#if entries && entries.length > 0}
        <ul class="entries" aria-label={t('area_screen.entries_label', { name: areaName(area) })}>
          {#each entries as entry (entry.id)}
            <li class:menu-open={menuFor === entry.id} oncontextmenu={event => openFromRow(event, trigger => showMenu(entry, trigger))}>
              {#if entry.kind === 'page'}
                {@const address = pageAddress(entry.id, entry.title)}
                <a class="label" href={address} onclick={event => router.follow(event, address)}>
                  <span class="glyph"></span><span class="title">{entry.title}</span>{#if entry.template}<TemplateMark template={entry.template} />{/if}{#if entry.own_grants}<OwnGrantsMark />{/if}
                </a>
              {:else}
                <button type="button" class="label" onclick={() => openFolder(entry)}>
                  <span class="glyph"><Icon name="folder" size={15} /></span><span class="title">{entry.title}</span>{#if entry.own_grants}<OwnGrantsMark />{/if}
                </button>
              {/if}
              {#if entryMenuItems(entry.kind, entry.role).length > 0}
                <EntryMenuButton title={entry.title} open={menuFor === entry.id} onopen={trigger => showMenu(entry, trigger)} />
              {/if}
            </li>
          {/each}
        </ul>
      {:else if entries}
        <div class="empty">
          <p>{t('area_screen.empty')}</p>
          {#if writable}
            <button type="button" class="btn primary" onclick={askForNewPage}>
              <Icon name="plus" size={14} /> {t('area_screen.create_first')}
            </button>
          {/if}
        </div>
      {/if}

      {#if area.role === 'admin' && !area.personal}
        <!-- Created anew whenever the Role changes, so it never shows a stale list. -->
        {#key area.role}
          <Grants areaId={id} onrolechange={rolesChanged} />
        {/key}
      {/if}
      {#if shares}
        <AreaShareLinks areaId={id} />
      {/if}
    {/if}
  </main>

  <EntryMenu bind:this={menu} onclose={() => (menuFor = null)} />
  <PdfExportDialog bind:this={pdfDialog} />
  <MarkdownExportDialog bind:this={markdownDialog} />
  <ShareDialog bind:this={shareDialog} />
  <ImportsDialog bind:this={importsDialog} onundone={reload} />
  <ConfluenceImportDialog bind:this={confluenceDialog} />
  <DefaultTemplateDialog bind:this={defaultTemplateDialog} onchange={changed => (area = changed)} />
  <NameDialog bind:this={renameDialog} label={t('area_screen.name_label')} action={t('common.rename')} onsubmit={rename} />
  <NameDialog
    bind:this={newPageDialog}
    label={entries?.length ? t('area_screen.new_page_title', { name: area ? areaName(area) : '' }) : t('area_screen.first_page_title')}
    action={t('area_screen.create_page')}
    onsubmit={createPage}
  />
{/if}

<style>
  main {
    max-width: var(--width-text);
    margin: 0 auto;
    padding: var(--space-12) var(--space-6) var(--space-16);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .actions {
    display: flex;
    gap: var(--space-2);
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .icon-only {
    padding-inline: var(--space-2);
  }

  .menu hr {
    height: var(--line);
    margin: var(--space-1) var(--space-2);
    border: 0;
    background: var(--color-line);
  }

  .destructive {
    color: var(--color-danger);
  }

  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: var(--width-menu-s);
  }

  h1 {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
    font-size: var(--text-h1);
    font-weight: var(--weight-strong);
    letter-spacing: var(--tracking-display);
    line-height: var(--leading-tight);
  }

  .sub {
    margin: var(--space-2) 0 var(--space-8);
    color: var(--color-muted);
    font-size: var(--text-m);
  }

  .entries {
    margin: 0 calc(-1 * var(--space-3)) var(--space-8);
    padding: 0;
    list-style: none;
  }

  .entries li {
    display: flex;
    align-items: center;
    height: var(--height-row-l);
    padding-right: var(--space-2);
    border-radius: var(--radius-m);
    transition: background var(--dur-fast) var(--ease-out);
  }

  .entries li:hover,
  .entries li.menu-open {
    background: var(--color-side);
  }

  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-m);
    background: none;
    color: inherit;
    font-size: var(--text-base);
    font-weight: var(--weight-normal);
    text-align: left;
    text-decoration: none;
  }

  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--space-4);
    margin-right: var(--space-3);
    color: var(--color-muted);
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    display: grid;
    justify-items: start;
    gap: var(--space-4);
    margin-bottom: var(--space-8);
    padding: var(--space-8) 0;
    border-top: var(--line) solid var(--color-line);
  }

  .empty p {
    margin: 0;
    color: var(--color-text-2);
  }

  @media (max-width: 800px) {
    main {
      padding: var(--space-16) var(--space-4) var(--space-12);
    }
  }
</style>
