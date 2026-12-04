<script lang="ts">
  import { untrack } from 'svelte'
  import { areaName } from '../lib/areaName'
  import Logo from '../components/Logo.svelte'
  import { connectionRequest, pieces } from '../lib/connect'
  import { t } from '../lib/i18n.svelte'
  import type { Area, ConnectionRequest } from '../lib/operations.gen'
  import { call, OperationError } from '../lib/ops'
  import { session } from '../lib/session.svelte'

  // The screen is created anew for every request, so the query never changes underneath it.
  /** The app's OAuth request, as the authorization endpoint passed it on. */
  const props: { query: string } = $props()
  const request = connectionRequest(untrack(() => props.query))

  let asking = $state<ConnectionRequest | null>(null)
  let areas = $state.raw<Area[]>([])
  let error = $state<string | null>(null)
  let busy = $state(false)

  // Without opening "Limit access", the app gets what it asked for.
  let onlyReading = $state(false)
  let limitAreas = $state(false)
  let chosenAreas = $state<string[]>([])

  /** Whether the app will be able to change things, as the Member has limited it. */
  const changes = $derived(asking?.asks_to_change === true && !onlyReading)
  /** The limits chosen, in a few words, so they show while "Limit access" is closed. */
  const limits = $derived(
    [
      asking?.asks_to_change && onlyReading ? t('authorize_screen.limit_only_reading') : null,
      limitAreas ? t('authorize_screen.limit_areas', { count: chosenAreas.length }) : null,
    ].filter(Boolean),
  )

  $effect(() => {
    document.title = t('document.title', { screen: t('authorize_screen.title') })
  })

  Promise.all([
    call('describe_connection_request', { client_id: request.client_id, redirect_uri: request.redirect_uri, scope: request.scope }),
    call('list_areas', {}),
  ])
    .then(([found, areaList]) => {
      asking = found
      areas = areaList.areas
    })
    .catch(caught => (error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')))

  /** Sends the browser back to the app with the answer, which ends this page. */
  async function answer(allow: boolean) {
    busy = true
    try {
      const { redirect_to } = await call('answer_connection_request', {
        ...request,
        only_reading: onlyReading,
        area_ids: limitAreas ? chosenAreas : null,
        allow,
      })
      location.assign(redirect_to)
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
      busy = false
    }
  }
</script>

<main class="standalone">
  <div class="standalone-card">
    <div>
      <strong class="wordmark"><Logo size="var(--size-mark)" />Turtle</strong>
      {#if asking}
        <h1>{t('authorize_screen.heading', { app: asking.app_name, member: session.member?.name ?? '' })}</h1>
        <p class="muted">
          {#if changes}
            {t(limitAreas ? 'authorize_screen.can_change_in_chosen' : 'authorize_screen.can_change', { app: asking.app_name })}
          {:else}
            {t(limitAreas ? 'authorize_screen.can_read_in_chosen' : 'authorize_screen.can_read')}
          {/if}
        </p>
      {:else}
        <h1>{t('authorize_screen.title')}</h1>
      {/if}
    </div>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if asking}
      <div class="notice">
        <p>
          {#each pieces('authorize_screen.answer_goes_to', { domain: asking.redirect_domain }) as piece, index (index)}{#if piece.name}<strong
                class="domain">{piece.text}</strong
              >{:else}{piece.text}{/if}{/each}
        </p>
      </div>
      <details class="limit">
        <summary>
          {t('authorize_screen.limit_access')}
          {#if limits.length > 0}<small class="hint">· {limits.join(', ')}</small>{/if}
        </summary>
        <div class="stack">
          {#if asking.asks_to_change}
            <label class="check">
              <input type="checkbox" bind:checked={onlyReading} />
              {t('authorize_screen.only_reading')}
            </label>
          {:else}
            <p class="hint">{t('authorize_screen.asks_only_to_read')}</p>
          {/if}
          <label class="check">
            <input type="checkbox" bind:checked={limitAreas} disabled={areas.length === 0} />
            {t('authorize_screen.only_chosen_areas')}
          </label>
          {#if limitAreas}
            <fieldset class="choices">
              <legend>{t('authorize_screen.areas_it_can_reach')}</legend>
              {#each areas as area (area.id)}
                <label class="check">
                  <input type="checkbox" value={area.id} bind:group={chosenAreas} />
                  {areaName(area)}
                </label>
              {/each}
            </fieldset>
          {/if}
        </div>
      </details>
      <div class="answer">
        <button type="button" class="btn" disabled={busy} onclick={() => answer(false)}>{t('authorize_screen.deny')}</button>
        <button
          type="button"
          class="btn primary"
          disabled={busy || (limitAreas && chosenAreas.length === 0)}
          onclick={() => answer(true)}>{t('authorize_screen.allow')}</button
        >
      </div>
    {/if}
  </div>
</main>

<style>
  .domain {
    word-break: break-all;
  }

  .limit > summary {
    cursor: pointer;
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
  }

  .limit[open] > summary {
    margin-bottom: var(--space-3);
  }

  .answer {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
