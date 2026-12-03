<script lang="ts">
  import { untrack } from 'svelte'
  import { access, revokeOnceSure, type Revoking } from '../lib/connectedApps'
  import { t } from '../lib/i18n.svelte'
  import { call } from '../lib/ops'
  import type { TokenSummary } from '../lib/operations.gen'
  import { exactTime, nowInSeconds } from '../lib/time'
  import TokenForm from './TokenForm.svelte'

  /** The Tokens of a standalone Agent, which only a Workspace Admin manages. */
  const { agentId }: { agentId: string } = $props()
  const agent_id = untrack(() => agentId)

  let tokens = $state.raw<TokenSummary[] | null>(null)
  let loadFailed = $state(false)
  const revoking = $state<Revoking>({ busy: false, error: null })

  call('list_tokens', { agent_id })
    .then(list => (tokens = list.tokens))
    .catch(() => (loadFailed = true))

  async function revoke(token: TokenSummary) {
    const question = {
      title: t('token_manager.revoke_title', { name: token.name }),
      message: t('token_manager.revoke_message'),
      action: t('token_manager.revoke'),
      destructive: true,
    }
    if (await revokeOnceSure(revoking, question, () => call('revoke_token', { id: token.id, agent_id }))) {
      tokens = tokens?.filter(known => known.id !== token.id) ?? null
    }
  }
</script>

{#if loadFailed}
  <p class="muted">{t('token_manager.load_failed')}</p>
{:else if tokens !== null}
  <TokenForm {agentId} placeholder={t('token_manager.name_placeholder')} oncreated={token => (tokens = [token, ...(tokens ?? [])])} />

  {#if revoking.error}
    <p class="error section" role="alert">{revoking.error}</p>
  {/if}

  {#if tokens.length === 0}
    <p class="muted section">{t('token_manager.none_yet')}</p>
  {:else}
    <ul class="list section">
      {#each tokens as token (token.id)}
        <li>
          <div class="item">
            <span class="item-name">{token.name}</span>
            <small class="hint">{access(token, nowInSeconds(), 'token_manager.all_areas_with_role')}</small>
            <small class="hint">
              {token.last_used_at ? t('token_manager.last_used', { time: exactTime(token.last_used_at) }) : t('connected_apps.never_used')} ·
              {t('token_manager.created', { time: exactTime(token.created_at) })}
            </small>
          </div>
          <button type="button" class="btn" disabled={revoking.busy} onclick={() => revoke(token)}>{t('token_manager.revoke')}</button>
        </li>
      {/each}
    </ul>
  {/if}
{/if}
