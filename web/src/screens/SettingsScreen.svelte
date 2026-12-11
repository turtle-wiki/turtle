<script lang="ts">
  /*
   * Settings: a navigation of its pages in two sections, You and, for a
   * Workspace Admin, Workspace (lib/settings.ts), beside the page chosen. On a
   * wide screen `/settings` opens the first page; on a narrow one it is the
   * list of pages, and each page leads back to it.
   */
  import type { Component } from 'svelte'
  import { t } from '../lib/i18n.svelte'
  import { router } from '../lib/router.svelte'
  import { profileAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'
  import { groupsCreated } from '../lib/palette.svelte'
  import { FIRST_SETTINGS_PAGE, SETTINGS_PAGES, settingsPagesFor, type SettingsPage, type SettingsPageId, type SettingsSection } from '../lib/settings'
  import AgentsScreen from './AgentsScreen.svelte'
  import AiAndAppsScreen from './AiAndAppsScreen.svelte'
  import BackupScreen from './BackupScreen.svelte'
  import DeletedAreasScreen from './DeletedAreasScreen.svelte'
  import GroupsScreen from './GroupsScreen.svelte'
  import LanguageScreen from './LanguageScreen.svelte'
  import MembersScreen from './MembersScreen.svelte'
  import NotificationsScreen from './NotificationsScreen.svelte'
  import PasswordScreen from './PasswordScreen.svelte'
  import PdfStylesScreen from './PdfStylesScreen.svelte'
  import ShareLinksScreen from './ShareLinksScreen.svelte'
  import SigningInScreen from './SigningInScreen.svelte'
  import WorkspaceAiAndAppsScreen from './WorkspaceAiAndAppsScreen.svelte'

  const { page }: { page: SettingsPageId | null } = $props()

  /** What each page with an address of its own shows. */
  const SCREENS: Record<Exclude<SettingsPageId, 'profile'>, Component> = {
    language: LanguageScreen,
    notifications: NotificationsScreen,
    password: PasswordScreen,
    'ai-and-apps': AiAndAppsScreen,
    members: MembersScreen,
    'signing-in': SigningInScreen,
    groups: GroupsScreen,
    'workspace-ai-and-apps': WorkspaceAiAndAppsScreen,
    agents: AgentsScreen,
    'share-links': ShareLinksScreen,
    'pdf-styles': PdfStylesScreen,
    backup: BackupScreen,
    'deleted-areas': DeletedAreasScreen,
  }

  const SECTIONS: { section: SettingsSection; heading: 'settings.you' | 'settings.workspace' }[] = [
    { section: 'you', heading: 'settings.you' },
    { section: 'workspace', heading: 'settings.workspace' },
  ]

  // The opposite of the narrow layout's media query below, so no width falls between the two.
  const WIDE = 'not all and (max-width: 800px)'

  const listed = $derived(session.member ? settingsPagesFor(session.member, session.passwordSignIn) : [])
  const shown = $derived(SETTINGS_PAGES.find(known => known.id === page) ?? null)
  /** A Workspace page asked for by someone who is no Workspace Admin. */
  const refused = $derived(shown?.section === 'workspace' && !session.member?.workspace_admin)
  const Screen = $derived(shown && shown.id !== 'profile' ? SCREENS[shown.id] : null)

  function addressOf(entry: SettingsPage): string {
    const member = session.member
    return entry.address ?? (member ? profileAddress(member.id, member.name) : '/')
  }

  // On a wide screen the list stands beside a page, so `/settings` alone shows the first one.
  $effect(() => {
    if (page !== null) return
    const wide = matchMedia(WIDE)
    const open = () => {
      if (wide.matches) router.replace(FIRST_SETTINGS_PAGE.address!)
    }
    open()
    wide.addEventListener('change', open)
    return () => wide.removeEventListener('change', open)
  })

  $effect(() => {
    // A page shown sets its own title; the list and a refused page have none of their own.
    if (page === null) document.title = t('document.title', { screen: t('settings.heading') })
    else if (refused && shown) document.title = t('document.title', { screen: t(shown.name) })
  })
</script>

<div class="settings" class:listing={page === null}>
  <nav class="pages" aria-labelledby="settings-heading">
    <!-- The heading of the screen while the list is all it shows; beside a page, that page's own is. -->
    <svelte:element this={page === null ? 'h1' : 'p'} class="heading" id="settings-heading">{t('settings.heading')}</svelte:element>
    {#each SECTIONS as { section, heading } (section)}
      {@const inSection = listed.filter(entry => entry.section === section)}
      {#if inSection.length}
        <h2 class="group" id="settings-{section}">{t(heading)}</h2>
        <ul aria-labelledby="settings-{section}">
          {#each inSection as entry (entry.id)}
            {@const address = addressOf(entry)}
            <li>
              <a href={address} aria-current={entry.id === page ? 'page' : undefined} onclick={event => router.follow(event, address)}>{t(entry.name)}</a>
            </li>
          {/each}
        </ul>
      {/if}
    {/each}
  </nav>

  {#if shown}
    <div class="page">
      <a class="back" href="/settings" onclick={event => router.follow(event, '/settings')}>
        <span aria-hidden="true">‹</span>
        {t('settings.back')}
      </a>
      {#if refused}
        <main class="screen">
          <h1>{t(shown.name)}</h1>
          <p class="lede">{t('settings.workspace_only')}</p>
        </main>
      {:else if Screen}
        {#key page === 'groups' ? groupsCreated.count : page}
          <Screen />
        {/key}
      {/if}
    </div>
  {/if}
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: var(--width-settings-nav) minmax(0, 1fr);
    align-items: start;
    min-height: 100%;
  }

  .pages {
    position: sticky;
    top: 0;
    padding: var(--space-12) var(--space-3) var(--space-6) var(--space-6);
  }

  .heading {
    margin: 0 0 var(--space-4);
    padding: 0 var(--space-2);
    font-size: var(--text-l);
    font-weight: var(--weight-strong);
  }

  .group {
    margin: var(--space-4) 0 var(--space-1);
    padding: 0 var(--space-2);
    color: var(--color-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-strong);
    letter-spacing: var(--tracking-small);
    text-transform: uppercase;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ul a {
    display: flex;
    align-items: center;
    min-height: var(--height-row);
    padding: 0 var(--space-2);
    border-radius: var(--radius-s);
    color: var(--color-text-2);
    font-size: var(--text-m);
    text-decoration: none;
    transition: background var(--dur-fast) var(--ease-out);
  }

  ul a:hover {
    background: var(--color-hover);
    color: var(--color-text);
  }

  ul a[aria-current='page'] {
    background: var(--color-accent-soft);
    color: var(--color-accent-text);
  }

  .page {
    min-width: 0;
  }

  /* The way back to the list of pages, only where the list is not beside the page. */
  .back {
    display: none;
  }

  @media (max-width: 800px) {
    .settings {
      grid-template-columns: minmax(0, 1fr);
    }

    .pages {
      position: static;
      padding: var(--space-8) var(--space-4);
    }

    /* A page takes the whole width; /settings alone is the list. */
    .settings:not(.listing) .pages {
      display: none;
    }

    ul a {
      min-height: var(--height-control);
    }

    .back {
      display: inline-flex;
      align-items: center;
      gap: var(--space-1);
      margin: var(--space-4) var(--space-4) 0;
      color: var(--color-muted);
      font-size: var(--text-s);
      text-decoration: none;
    }

    .back:hover {
      color: var(--color-text);
    }

    .page :global(.screen) {
      padding-top: var(--space-4);
    }
  }
</style>
