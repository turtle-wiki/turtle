<script lang="ts">
  /*
   * The start screen answers two questions: what do I want to write down,
   * and where was I working. Finding anything else is the search at the top
   * of the sidebar, the same on every screen.
   */
  import { shortcut } from '../lib/format'
  import { areaName } from '../lib/areaName'
  import QuickNotes from '../components/QuickNotes.svelte'
  import AreaMark from '../components/AreaMark.svelte'
  import RecentPages from '../components/RecentPages.svelte'
  import WaitingThreads from '../components/WaitingThreads.svelte'
  import { t } from '../lib/i18n.svelte'
  import { navigation } from '../lib/navigation.svelte'
  import { router } from '../lib/router.svelte'
  import { areaAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'
  import { areaToStartIn } from '../lib/start'

  // Quick Notes land in the Personal Area, so whoever has none gets no box.
  const personal = $derived(navigation.areas?.find(area => area.personal))
  let recent = $state<RecentPages>()

  $effect(() => {
    document.title = 'Turtle'
  })

  // Someone reading a Public Turtle without an account starts in its Areas,
  // and a Guest in theirs: in the Area itself when there is only one.
  $effect(() => {
    const areas = navigation.areas
    const area = areas && areaToStartIn(areas, { guest: !!session.member?.guest, reader: session.reader })
    if (area) router.replace(areaAddress(area.id, area.name))
  })
</script>

<main>
  {#if session.reader}
    {#if navigation.areas && navigation.areas.length !== 1}
      <h1 class="heading">{t('start_screen.areas')}</h1>
      {#if navigation.areas.length === 0}
        <p class="hint">{t('start_screen.nothing_public')}</p>
      {:else}
        <ul class="areas">
          {#each navigation.areas as area (area.id)}
            {@const address = areaAddress(area.id, area.name)}
            <li>
              <a href={address} onclick={event => router.follow(event, address)}><AreaMark {area} /> {areaName(area)}</a>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  {:else if personal && session.member}
    <QuickNotes {personal} memberId={session.member.id} onsaved={() => recent?.load()} />
  {:else if session.member?.guest && navigation.areas?.length === 0}
    <p class="hint">{t('start_screen.guest_without_area')}</p>
  {:else if navigation.areas}
    <p class="hint">{t('start_screen.open_hint', { shortcut: shortcut('Mod+K') })}</p>
  {/if}
  {#if !session.reader}
    <WaitingThreads />
    <RecentPages bind:this={recent} />
  {/if}
</main>

<style>
  main {
    max-width: calc(var(--width-start) + 2 * var(--space-6));
    margin: 0 auto;
    padding: var(--space-start-top) var(--space-6) var(--space-16);
  }

  .heading {
    margin: 0 0 var(--space-4);
    font-size: var(--text-h2);
    font-weight: var(--weight-strong);
    letter-spacing: var(--tracking-heading);
  }

  .areas {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .areas a {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-m);
    font-size: var(--text-m);
    text-decoration: none;
  }

  .areas a:hover {
    background: var(--color-hover);
  }

  .hint {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-m);
  }

  @media (max-width: 800px) {
    main {
      padding: var(--space-12) var(--space-4);
    }
  }
</style>
