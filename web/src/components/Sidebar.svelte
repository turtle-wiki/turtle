<script lang="ts">
  /*
   * The sidebar of every screen in the shell: the search, the Areas the
   * person can read with the tree of each open one beneath its name, ending in
   * its Trash for those who can see it, and at
   * the foot the menu with one's own Profile, Settings, the appearance,
   * signing out and which Release of Turtle this is.
   */
  import { onDestroy, untrack } from 'svelte'
  import { areaName } from '../lib/areaName'
  import { fullTitleWhenCut } from '../lib/fullTitle'
  import { APPEARANCES, appearance, chooseAppearance, type Appearance } from '../lib/appearance.svelte'
  import { t } from '../lib/i18n.svelte'
  import { cubicOut } from 'svelte/easing'
  import { menuKeys, openMenu } from '../lib/menu'
  import { dur } from '../lib/motion'
  import { navigation } from '../lib/navigation.svelte'
  import { call } from '../lib/ops'
  import type { Area, Kind } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { areaAddress, pageAddress, profileAddress, trashAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'
  import { moveEntry, topPlace } from '../lib/move'
  import { reportFailure } from '../lib/toasts'
  import { createEntry, foldable } from '../lib/tree'
  import { templatesFor } from '../lib/templates'
  import { folding, OPEN_WHILE_DRAGGING_MS, openAreas, ui } from '../lib/ui.svelte'
  import AreaMark from './AreaMark.svelte'
  import Icon from './Icon.svelte'
  import Logo from './Logo.svelte'
  import NameDialog from './NameDialog.svelte'
  import SearchBox from './SearchBox.svelte'
  import SidebarTree from './SidebarTree.svelte'

  const route = $derived(router.route)
  const currentPageId = $derived(route.screen === 'page' ? route.id : null)
  const currentAreaId = $derived(route.screen === 'area' ? route.id : null)
  const currentTrashOf = $derived(route.screen === 'trash' ? route.areaId : null)
  /** The Area the search covers unless it is widened: the one being looked at. */
  const searchAreaId = $derived(currentAreaId ?? (currentPageId ? (ui.openPage?.areaId ?? null) : null))
  const searchArea = $derived(navigation.areas?.find(area => area.id === searchAreaId))

  void navigation.refreshAreas()
  // The next person to sign in here starts from nothing.
  onDestroy(() => navigation.forget())

  // The tree of each open Area is fetched once it is opened. Only once the list
  // of Areas confirms it: an Area kept open in this browser that the person can
  // no longer read, or that someone else signed in here opened, is dropped
  // quietly rather than failing with a toast.
  $effect(() => {
    const known = navigation.areas
    const ids = openAreas.ids()
    if (!known) return
    const readable = new Set(known.map(area => area.id))
    untrack(() => ids.filter(id => readable.has(id)).forEach(id => void navigation.showTree(id)))
  })

  // An Area the person can no longer read does not stay open.
  $effect(() => {
    const areas = navigation.areas
    if (areas) untrack(() => openAreas.keepOnly(areas.map(area => area.id)))
  })

  /* A click opens the Area and shows its tree; a second click on the Area
     that is already on the screen folds the tree away again. */
  function openArea(event: MouseEvent, area: Area) {
    if (openAreas.has(area.id) && currentAreaId === area.id) {
      event.preventDefault()
      openAreas.close(area.id)
      return
    }
    router.follow(event, areaAddress(area.id, area.name))
    if (event.defaultPrevented) openAreas.open(area.id)
  }

  const collapseAll = (area: Area) => folding.fold(area.id, foldable(navigation.tree(area.id) ?? []))
  // An Area opened with Alt for the first time has no tree yet; what is in it is known once it is loaded.
  async function expandAll(area: Area) {
    await navigation.showTree(area.id)
    folding.unfold(area.id, foldable(navigation.tree(area.id) ?? []))
  }

  /* The chevron shows and hides the tree without leaving the screen. With
     Option or Alt held it also opens or closes everything inside, as in Finder. */
  function toggleArea(event: MouseEvent, area: Area) {
    const opening = !openAreas.has(area.id)
    openAreas.toggle(area.id)
    if (event.altKey) void (opening ? expandAll : collapseAll)(area)
  }

  /* ---- Dropping a row on the head of an Area ---------------------------- */

  /** The Area whose head a dragged row is over, which it would go to the top of. */
  let dropOnArea = $state<string | null>(null)
  let openTimer: ReturnType<typeof setTimeout> | undefined

  function dragOverArea(event: DragEvent, area: Area) {
    if (!ui.dragging || area.role === 'read') return
    event.preventDefault()
    if (dropOnArea === area.id) return
    dropOnArea = area.id
    clearTimeout(openTimer)
    // Held still over a closed Area, the drag opens it, so a place inside can be reached.
    if (!openAreas.has(area.id)) openTimer = setTimeout(() => openAreas.open(area.id), OPEN_WHILE_DRAGGING_MS)
  }

  function dragLeaveArea(event: DragEvent, area: Area) {
    // Moving onto the chevron or a tool is still over the head.
    if ((event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) return
    if (dropOnArea === area.id) dropOnArea = null
    clearTimeout(openTimer)
  }

  async function dropOnHead(event: DragEvent, area: Area) {
    event.preventDefault()
    clearTimeout(openTimer)
    dropOnArea = null
    const entry = ui.dragging && { ...ui.dragging }
    ui.dragging = null
    if (!entry || area.role === 'read') return
    try {
      const entries = navigation.tree(area.id) ?? (await navigation.loadTree(area.id)).entries
      const place = topPlace(entries, entry.id)
      if (place) await moveEntry(entry, { area_id: area.id, ...place }, areaIds => navigation.reloadTrees(areaIds))
    } catch (caught) {
      reportFailure(caught, t('sidebar_tree.not_moved', { title: entry.title }))
    }
  }

  /* ---- The menu of an Area ---------------------------------------------- */

  let areaMenu: HTMLDivElement
  /** The Area whose menu is open. */
  let menuFor = $state.raw<Area | null>(null)

  function openAreaMenu(event: MouseEvent, area: Area) {
    menuFor = area
    openMenu(areaMenu, event.currentTarget as HTMLElement)
  }

  function closeOthers() {
    areaMenu.hidePopover()
    if (menuFor) openAreas.closeOthers(menuFor.id)
  }

  function fold(all: (area: Area) => void) {
    areaMenu.hidePopover()
    if (menuFor) all(menuFor)
  }

  /* ---- New Area, and new Page or Folder at the top of an Area ---------- */

  let areaDialog: NameDialog
  let entryDialog: NameDialog
  let newMenu: HTMLDivElement
  /** The Area the "New" menu was opened for, and what was picked there. */
  let newIn = $state.raw<Area | null>(null)
  let newKind = $state<Kind>('page')
  /** The Area whose "New" menu is open now, which keeps its tools showing. */
  let newMenuFor = $state<string | null>(null)

  async function createArea(name: string) {
    const area = await call('create_area', { name })
    await navigation.refreshAreas()
    router.navigate(areaAddress(area.id, area.name))
  }

  function openNewMenu(event: MouseEvent, area: Area) {
    newIn = area
    newMenuFor = area.id
    openMenu(newMenu, event.currentTarget as HTMLElement)
  }

  async function askForTitle(kind: Kind) {
    newKind = kind
    newMenu.hidePopover()
    // A new Page may start from a Template; a Folder has none.
    const area = newIn
    const templates = kind === 'page' && area ? await templatesFor(area.id) : []
    // Another Area's "+" may have been chosen meanwhile; its Templates would be the wrong ones.
    if (newIn !== area || newKind !== kind) return
    entryDialog.open('', templates)
  }

  async function createAtTop(title: string, templateId?: string) {
    const area = newIn
    if (!area) return
    const entry = await createEntry(newKind, { area_id: area.id, title, template_id: templateId })
    try {
      await navigation.loadTree(area.id)
    } catch (caught) {
      reportFailure(caught, t('sidebar.area_tree_not_reloaded'))
    }
    if (entry.kind === 'page') router.navigate(pageAddress(entry.id, entry.title))
  }

  /* ---- The menu at the foot --------------------------------------------- */

  let accountMenu: HTMLDivElement

  function go(event: MouseEvent, address: string) {
    router.follow(event, address)
    accountMenu.hidePopover()
  }

  function choose(choice: Appearance) {
    chooseAppearance(choice)
    accountMenu.hidePopover()
  }

  async function signOut() {
    accountMenu.hidePopover()
    try {
      await session.signOut()
      router.navigate('/sign-in')
    } catch (caught) {
      reportFailure(caught, t('sidebar.sign_out_failed'))
    }
  }

  function unfold(node: HTMLElement) {
    const height = node.offsetHeight
    return {
      duration: dur('--dur-base'),
      easing: cubicOut,
      css: (t: number) => `height:${t * height}px;opacity:${t};overflow:hidden`,
    }
  }
</script>

{#snippet areaRow(area: Area)}
        {@const open = openAreas.has(area.id)}
        {@const tree = navigation.tree(area.id)}
        {@const address = areaAddress(area.id, area.name)}
        {@const trashSize = navigation.trashSize(area.id)}
        {@const toTrash = trashAddress(area.id, area.name)}
        <section class="area" class:open>
          <div
            class="area-head"
            class:current={currentAreaId === area.id}
            class:menu-open={menuFor?.id === area.id || newMenuFor === area.id}
            class:drop-on={dropOnArea === area.id}
            role="group"
            ondragover={event => dragOverArea(event, area)}
            ondragleave={event => dragLeaveArea(event, area)}
            ondrop={event => dropOnHead(event, area)}
          >
            <button
              type="button"
              class="chevron"
              class:open
              aria-expanded={open}
              aria-label={open ? t('sidebar.hide_pages_of', { area: areaName(area) }) : t('sidebar.show_pages_of', { area: areaName(area) })}
              title={open ? t('sidebar.hide_pages_hint') : t('sidebar.show_pages_hint')}
              onclick={event => toggleArea(event, area)}
            >
              <Icon name="chevron" size={14} />
            </button>
            <a
              class="area-name"
              href={address}
              aria-current={currentAreaId === area.id ? 'page' : undefined}
              onclick={event => openArea(event, area)}
            >
              <AreaMark {area} />
              <span class="title" {@attach fullTitleWhenCut}>{areaName(area)}</span>
            </a>
            <div class="tools">
              {#if open}
                <button
                  type="button"
                  class="icon-btn"
                  title={t('sidebar.more')}
                  aria-label={t('sidebar.more_for', { area: areaName(area) })}
                  aria-haspopup="menu"
                  onclick={event => openAreaMenu(event, area)}
                >
                  <Icon name="more" size={14} />
                </button>
              {/if}
              {#if area.role !== 'read'}
                <button
                  type="button"
                  class="icon-btn"
                  title={t('sidebar.new_entry')}
                  aria-label={t('sidebar.new_in', { area: areaName(area) })}
                  aria-haspopup="menu"
                  onclick={event => openNewMenu(event, area)}
                >
                  <Icon name="plus" size={14} />
                </button>
              {/if}
            </div>
          </div>
          {#if open && tree}
            <div class="tree" transition:unfold>
              {#if tree.length > 0}
                <SidebarTree {area} entries={tree} currentId={currentPageId} />
              {:else}
                <p class="note indented">{t('sidebar.no_pages')}</p>
              {/if}
              {#if trashSize != null}
                <a
                  class="trash-row"
                  href={toTrash}
                  aria-current={currentTrashOf === area.id ? 'page' : undefined}
                  aria-label={trashSize > 0 ? t('sidebar.trash_of_count', { area: areaName(area), count: trashSize }) : t('sidebar.trash_of_empty', { area: areaName(area) })}
                  onclick={event => router.follow(event, toTrash)}
                >
                  <Icon name="trash" size={14} />
                  <span class="title">{t('sidebar.trash')}</span>
                  {#if trashSize > 0}<span class="count">{trashSize}</span>{/if}
                </a>
              {/if}
            </div>
          {/if}
        </section>
{/snippet}

<nav class="side" aria-label={t('sidebar.areas')}>
  <div class="top">
    <a class="brand" href="/" onclick={event => router.follow(event, '/')}>
      <Logo size="var(--size-mark)" />
      Turtle
    </a>
  </div>

  <div class="search"><SearchBox area={searchArea} /></div>

  <div class="areas">
    {#if navigation.areas === null}
      {#if navigation.areasFailed}
        <p class="note">{t('sidebar.areas_not_loaded')}</p>
      {/if}
    {:else}
      {#each navigation.areas.filter(area => area.personal) as area (area.id)}
        {@render areaRow(area)}
      {/each}
      {#if navigation.areas.some(area => !area.personal)}
        <h2 class="group">{t('sidebar.areas')}</h2>
      {/if}
      {#each navigation.areas.filter(area => !area.personal) as area (area.id)}
        {@render areaRow(area)}
      {/each}
      {#if !session.reader && !session.member?.guest}
        <button type="button" class="new-area" onclick={() => areaDialog.open()}>
          <Icon name="plus" size={14} /> {t('sidebar.new_area')}
        </button>
      {/if}
    {/if}
  </div>

  <div class="foot">
    {#if session.reader}
      <!-- Someone reading a Public Turtle without an account signs in to change anything. -->
      <a class="btn sign-in" href="/sign-in" onclick={event => router.follow(event, '/sign-in')}>{t('sidebar.sign_in')}</a>
    {:else}
      <button
        type="button"
        class="account"
        aria-haspopup="menu"
        onclick={event => openMenu(accountMenu, event.currentTarget, 'above')}
      >
        <span class="title">{session.member?.name}</span>
        <Icon name="chevron" size={14} />
      </button>
    {/if}
  </div>
</nav>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={menuFor ? t('sidebar.more_for', { area: areaName(menuFor) }) : t('sidebar.more')}
  popover
  bind:this={areaMenu}
  onkeydown={menuKeys}
  ontoggle={event => event.newState === 'closed' && (menuFor = null)}
>
  <button type="button" class="menu-item" role="menuitem" onclick={() => fold(expandAll)}>{t('sidebar.unfold_all')}</button>
  <button type="button" class="menu-item" role="menuitem" onclick={() => fold(collapseAll)}>{t('sidebar.fold_all')}</button>
  {#if openAreas.size > 1}
    <button type="button" class="menu-item" role="menuitem" onclick={closeOthers}>{t('sidebar.close_others')}</button>
  {/if}
</div>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={newIn ? t('sidebar.new_in', { area: areaName(newIn) }) : t('sidebar.new')}
  popover
  bind:this={newMenu}
  onkeydown={menuKeys}
  ontoggle={event => event.newState === 'closed' && (newMenuFor = null)}
>
  <button type="button" class="menu-item" role="menuitem" onclick={() => askForTitle('page')}>{t('sidebar.page')}</button>
  <button type="button" class="menu-item" role="menuitem" onclick={() => askForTitle('folder')}>{t('sidebar.folder')}</button>
</div>

<div class="menu" role="menu" tabindex="-1" aria-label={t('sidebar.account_menu')} popover bind:this={accountMenu} onkeydown={menuKeys}>
  {#if session.member}
    {@const own = profileAddress(session.member.id, session.member.name)}
    <a class="menu-item" role="menuitem" href={own} onclick={event => go(event, own)}>{t('sidebar.your_profile')}</a>
  {/if}
  <a class="menu-item" role="menuitem" href="/settings" onclick={event => go(event, '/settings')}>{t('sidebar.settings')}</a>
  <hr />
  <div role="group" aria-labelledby="appearance-label">
    <p class="menu-label" id="appearance-label">{t('sidebar.appearance')}</p>
    {#each APPEARANCES as { value, label } (value)}
      <button
        type="button"
        class="menu-item choice"
        role="menuitemradio"
        aria-checked={appearance.choice === value}
        onclick={() => choose(value)}
      >
        {t(label)}
        {#if appearance.choice === value}<Icon name="check" size={14} />{/if}
      </button>
    {/each}
  </div>
  <hr />
  <button type="button" class="menu-item" role="menuitem" onclick={signOut}>{t('sidebar.sign_out')}</button>
  {#if session.release}
    {@const { number, notes } = session.release}
    {#if notes}
      <a class="menu-label release" href={notes} target="_blank" rel="noopener noreferrer">Turtle {number}</a>
    {:else}
      <p class="menu-label release">Turtle {number}</p>
    {/if}
  {/if}
</div>

<NameDialog bind:this={areaDialog} label={t('sidebar.new_area_label')} action={t('sidebar.create_area')} onsubmit={createArea} />
<NameDialog
  bind:this={entryDialog}
  label={t(newKind === 'page' ? 'sidebar.new_page_label' : 'sidebar.new_folder_label', { area: newIn ? areaName(newIn) : '' })}
  action={t(newKind === 'page' ? 'sidebar.create_page' : 'sidebar.create_folder')}
  onsubmit={createAtTop}
/>

<style>
  .side {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--color-side);
    border-right: var(--line) solid var(--color-line);
  }

  .top {
    flex: none;
    display: flex;
    align-items: center;
    height: var(--height-bar);
    padding: 0 var(--space-4);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-m);
    font-weight: var(--weight-strong);
    letter-spacing: var(--tracking-heading);
    text-decoration: none;
  }


  .search {
    flex: none;
    margin: 0 var(--space-3) var(--space-3);
  }

  .areas {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 var(--space-2) var(--space-4);
    scrollbar-width: thin;
  }

  /* The whole row is the Area: hover and selection span it, and its tools sit inside it on the right. */
  .area-head {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    height: var(--height-control);
    background: var(--color-side);
  }

  .area-head::before {
    content: '';
    position: absolute;
    inset: calc((var(--height-control) - var(--height-row)) / 2) 0;
    z-index: -1;
    border-radius: var(--radius-s);
    transition: background var(--dur-fast) var(--ease-out);
  }

  .area-head:hover::before {
    background: var(--color-hover);
  }

  .area-head.current::before {
    background: var(--color-accent-soft);
  }

  .area-head.drop-on::before {
    background: var(--color-focus-soft);
  }

  .area-head.current .area-name {
    color: var(--color-accent-text);
  }

  .chevron {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--size-chevron);
    height: var(--size-chevron);
    margin-left: var(--space-half);
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--color-muted);
  }

  .chevron:hover {
    background: var(--color-line);
    color: var(--color-text);
  }

  .chevron :global(svg) {
    transition: transform var(--dur-base) var(--ease-out);
  }

  .chevron.open :global(svg) {
    transform: rotate(90deg);
  }

  .area-name {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    align-self: stretch;
    padding: 0 var(--space-1);
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
    text-decoration: none;
  }

  .area.open .area-name {
    font-weight: var(--weight-strong);
  }

  /* Shared Areas under a small heading, apart from the Personal Area above. */
  .group {
    margin: var(--space-4) 0 var(--space-1);
    padding: 0 var(--space-2);
    color: var(--color-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-strong);
    letter-spacing: var(--tracking-small);
    text-transform: uppercase;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Shown while the row is pointed at or has the focus, so the name keeps the room otherwise. */
  .tools {
    display: flex;
    gap: var(--space-half);
    padding-right: var(--space-half);
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease-out);
  }

  .area-head:hover .tools,
  .area-head:focus-within .tools,
  .area-head.menu-open .tools {
    opacity: 1;
  }

  @media (hover: none) {
    .tools {
      opacity: 1;
    }
  }

  .tree {
    padding-top: var(--space-half);
  }

  .note {
    margin: var(--space-1) 0 var(--space-2);
    padding: 0 var(--space-2);
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .note.indented {
    padding-left: calc(var(--space-2) + var(--space-5));
  }

  .trash-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--height-row);
    margin-top: var(--space-1);
    padding: 0 var(--space-2) 0 calc(var(--space-2) + var(--space-5));
    border-radius: var(--radius-s);
    color: var(--color-muted);
    font-size: var(--text-m);
    text-decoration: none;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .trash-row:hover {
    background: var(--color-hover);
    color: var(--color-text);
  }

  .trash-row[aria-current='page'] {
    background: var(--color-accent-soft);
    color: var(--color-accent-text);
  }

  .trash-row .title {
    flex: 1;
  }

  .count {
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
  }

  .new-area {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: var(--height-row);
    margin-top: var(--space-2);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--color-muted);
    font-size: var(--text-m);
    font-weight: var(--weight-normal);
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .new-area:hover {
    background: var(--color-hover);
    color: var(--color-text);
  }

  .foot {
    flex: none;
    padding: var(--space-2);
    border-top: var(--line) solid var(--color-line);
  }

  .account {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    width: 100%;
    height: var(--height-control);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--color-text-2);
    font-size: var(--text-s);
    font-weight: var(--weight-normal);
    transition: background var(--dur-fast) var(--ease-out);
  }

  .sign-in {
    width: 100%;
    justify-content: center;
    text-decoration: none;
  }

  .account:hover {
    background: var(--color-hover);
  }

  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: var(--width-menu-s);
  }

  .menu-label {
    margin: 0;
    padding: var(--space-1) var(--space-3);
    color: var(--color-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
  }

  .release {
    display: block;
    font-weight: var(--weight-normal);
    text-decoration: none;
  }

  a.release:hover {
    color: var(--color-text-2);
    text-decoration: underline;
  }

  .choice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .menu hr {
    height: var(--line);
    margin: var(--space-1) var(--space-2);
    border: 0;
    background: var(--color-line);
  }
</style>
