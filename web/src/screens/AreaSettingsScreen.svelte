<script lang="ts">
  /*
   * Area settings: how an Area is set up, in one place, for its Admins. Its
   * name and mark, the Template its new Pages start from, who has access, its Share
   * Links, its imports and, set apart at the end, deleting it. A Personal
   * Area has only what applies to it: the Template and the imports.
   */
  import { untrack } from 'svelte'
  import { toast } from 'svelte-sonner'
  import AreaMarkPicker from '../components/AreaMarkPicker.svelte'
  import AreaShareLinks from '../components/AreaShareLinks.svelte'
  import DefaultTemplate from '../components/DefaultTemplate.svelte'
  import Grants from '../components/Grants.svelte'
  import ImportsList from '../components/ImportsList.svelte'
  import NameDialog from '../components/NameDialog.svelte'
  import ShareDialog from '../components/ShareDialog.svelte'
  import { areaName } from '../lib/areaName'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { navigation } from '../lib/navigation.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Area } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { areaAddress, areaSettingsAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'
  import { mayShare } from '../lib/shareLinks'
  import { reportFailure } from '../lib/toasts'
  import { UNDO_DURATION } from '../lib/trash'
  import { openAreas } from '../lib/ui.svelte'
  import NotFoundScreen from './NotFoundScreen.svelte'

  // The screen is created anew for every Area, so the ID never changes underneath it.
  const props: { areaId: string } = $props()
  const id = untrack(() => props.areaId)

  let area = $state.raw<Area | null>(null)
  /** Set when the Area does not exist or the caller may not read it; the two look the same. */
  let missing = $state(false)
  let loadFailed = $state(false)

  /** Only an Admin of the whole Area, which a Member is of their Personal Area, changes its settings. */
  const admin = $derived(area !== null && area.role === 'admin' && !area.partial && !session.reader)
  const shares = $derived(area !== null && mayShare(area, !!session.demo))

  // The sidebar shows the tree of the Area whose settings these are.
  openAreas.open(id)

  async function load() {
    try {
      area = (await navigation.loadTree(id)).area
    } catch (caught) {
      if (caught instanceof OperationError && caught.kind === 'not_found') missing = true
      else loadFailed = true
    }
  }
  void load()

  /** A Grant changed, and with it perhaps the caller's Role here and which Areas they can read. */
  async function rolesChanged() {
    await Promise.all([reload(), navigation.refreshAreas()])
  }

  /** Loads the Area again after a change; a failure keeps the screen and says so. */
  async function reload() {
    try {
      area = (await navigation.loadTree(id)).area
    } catch (caught) {
      // Access may have been lost in the meantime; that looks like any other missing Area.
      if (caught instanceof OperationError && caught.kind === 'not_found') missing = true
      else toast.error(t('common.tree_not_reloaded'))
    }
  }

  $effect(() => {
    if (area) document.title = t('document.title', { screen: t('area_settings.document_title', { area: areaName(area) }) })
  })

  /*
   * The Area renamed elsewhere, from the command palette say, shows up in
   * the list of Areas; its new name is taken over here as well.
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
    const address = areaSettingsAddress(area.id, area.name)
    if (location.pathname !== address) router.replace(address)
  })

  let renameDialog = $state<NameDialog>()
  let shareDialog = $state<ShareDialog>()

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
</script>

{#if missing}
  <NotFoundScreen />
{:else}
  <main class="screen">
    {#if loadFailed}
      <h1>{t('area_settings.title')}</h1>
      <p class="muted section">{t('area_screen.load_failed')}</p>
    {:else if area}
      {@const back = areaAddress(area.id, area.name)}
      <h1>{t('area_settings.title')}</h1>
      <p class="lede">
        <a href={back} onclick={event => router.follow(event, back)}>{areaName(area)}</a>
      </p>
      {#if !admin}
        <p class="muted section">{t('area_settings.not_admin')}</p>
      {:else}
        {#if !area.personal}
          <section class="section stack" aria-labelledby="area-name-title">
            <h2 class="section-title" id="area-name-title">{t('area_settings.name_heading')}</h2>
            <div class="controls">
              <span class="grow name">{area.name}</span>
              <button type="button" class="btn" onclick={() => renameDialog?.open(area?.name)}>{t('common.rename')}</button>
            </div>
            <AreaMarkPicker
              {area}
              onchange={changed => {
                area = changed
                void navigation.refreshAreas()
              }}
            />
          </section>
        {/if}

        <DefaultTemplate {area} onchange={changed => (area = changed)} />

        {#if !area.personal}
          <!-- Created anew whenever the Role changes, so it never shows a stale list. -->
          {#key area.role}
            <Grants areaId={id} onrolechange={rolesChanged} />
          {/key}
        {/if}

        {#if shares}
          <AreaShareLinks areaId={id} onshare={() => area && shareDialog?.open(area)} />
        {/if}

        <section class="section stack" aria-labelledby="area-imports-title">
          <h2 class="section-title" id="area-imports-title">{t('area_settings.imports_heading')}</h2>
          <ImportsList areaId={id} onundone={() => navigation.loadTree(id).catch(() => {})} />
        </section>

        {#if !area.personal}
          <section class="section stack danger-zone" aria-labelledby="area-delete-title">
            <h2 class="section-title" id="area-delete-title">{t('area_screen.delete_action')}</h2>
            <p class="muted">{t('area_settings.delete_hint')}</p>
            <button type="button" class="btn danger" onclick={deleteArea}>{t('area_screen.delete_menu')}</button>
          </section>
        {/if}
      {/if}
    {/if}
  </main>

  <ShareDialog bind:this={shareDialog} />
  <NameDialog bind:this={renameDialog} label={t('area_screen.name_label')} action={t('common.rename')} onsubmit={rename} />
{/if}

<style>
  .name {
    overflow-wrap: anywhere;
    font-size: var(--text-base);
  }

  /* Deleting is set apart from the settings above it. */
  .danger-zone {
    margin-top: var(--space-12);
    padding-top: var(--space-6);
    border-top: var(--line) solid var(--color-line);
  }
</style>
