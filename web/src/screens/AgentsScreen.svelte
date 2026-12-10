<script lang="ts">
  import TokenManager from '../components/TokenManager.svelte'
  import { ask } from '../lib/confirm.svelte'
  import { locale, t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { AgentEntry } from '../lib/operations.gen'

  let agents = $state.raw<AgentEntry[] | null>(null)
  let loadError = $state<string | null>(null)
  let name = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** The Agent whose Tokens are open, if any. */
  let openTokens = $state<string | null>(null)
  /** The Agent being renamed, with the name typed so far. */
  let renaming = $state<{ id: string; name: string } | null>(null)

  call('list_agents', {})
    .then(list => (agents = list.agents))
    .catch(caught => {
      loadError =
        caught instanceof OperationError && caught.kind === 'not_permitted'
          ? t('agents_screen.not_permitted')
          : t('agents_screen.load_failed')
    })

  $effect(() => {
    document.title = t('document.title', { screen: t('agents_screen.title') })
  })

  /** Runs an operation, showing what went wrong if it fails. */
  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    try {
      await run()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  /** Puts a new or changed Agent into the list, kept in order of name. */
  function changed(entry: AgentEntry) {
    const others = (agents ?? []).filter(known => known.id !== entry.id)
    agents = [...others, entry].sort((a, b) => a.name.localeCompare(b.name, locale(), { sensitivity: 'base' }))
  }

  function create(event: SubmitEvent) {
    event.preventDefault()
    return attempt(async () => {
      const agent = await call('create_agent', { name })
      changed(agent)
      name = ''
      openTokens = agent.id
    })
  }

  function rename(event: SubmitEvent) {
    event.preventDefault()
    const target = renaming
    if (!target) return
    return attempt(async () => {
      changed(await call('rename_agent', target))
      renaming = null
    })
  }

  async function deactivate(agent: AgentEntry) {
    const sure = await ask({
      title: t('agents_screen.deactivate_title', { name: agent.name }),
      message: t('agents_screen.deactivate_message'),
      action: t('agents_screen.deactivate'),
      destructive: true,
    })
    if (!sure) return
    return attempt(async () => {
      changed(await call('deactivate_agent', { id: agent.id }))
      if (openTokens === agent.id) openTokens = null
    })
  }
</script>

<main class="screen">
  <h1>{t('agents_screen.title')}</h1>
  <p class="lede">
    {t('agents.explained')}
    {t('agents_screen.lede')}
  </p>
  {#if loadError}
    <p class="muted">{loadError}</p>
  {:else if agents !== null}
    <form class="controls" onsubmit={create}>
      <input class="input grow" aria-label={t('agents_screen.new_name_label')}
        placeholder={t('agents_screen.new_name_placeholder')} required autocomplete="off" bind:value={name} />
      <button type="submit" class="btn primary" disabled={busy}>{t('agents_screen.create')}</button>
    </form>

    {#if error}
      <p class="error section" role="alert">{error}</p>
    {/if}

    {#if agents.length === 0}
      <p class="muted section">{t('agents_screen.none_yet')}</p>
    {:else}
      <ul class="list section">
        {#each agents as agent (agent.id)}
          <li class:inactive={!agent.active}>
            {#if renaming?.id === agent.id}
              <form class="controls" onsubmit={rename}>
                <input class="input grow" aria-label={t('agents_screen.rename_label', { name: agent.name })} required autocomplete="off" bind:value={renaming.name} />
                <button type="submit" class="btn primary" disabled={busy}>{t('common.save')}</button>
                <button type="button" class="btn" onclick={() => (renaming = null)}>{t('common.cancel')}</button>
              </form>
            {:else}
              <div class="item">
                <span class="item-name">{agent.name}</span>
                <small class="hint">{t(agent.active ? 'agents_screen.agent' : 'agents_screen.agent_deactivated')}</small>
              </div>
              {#if agent.active}
                <div class="controls">
                  <button
                    type="button"
                    class="btn"
                    aria-expanded={openTokens === agent.id}
                    onclick={() => (openTokens = openTokens === agent.id ? null : agent.id)}
                  >
                    {t('agents_screen.tokens')}
                  </button>
                  <button type="button" class="btn" disabled={busy} onclick={() => (renaming = { id: agent.id, name: agent.name })}>{t('common.rename')}</button>
                  <button type="button" class="btn" disabled={busy} onclick={() => deactivate(agent)}>{t('agents_screen.deactivate')}</button>
                </div>
              {/if}
            {/if}
            {#if openTokens === agent.id && agent.active}
              <div class="detail">
                {#key agent.id}
                  <TokenManager agentId={agent.id} />
                {/key}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</main>
