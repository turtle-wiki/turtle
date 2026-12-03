<script lang="ts">
  import { tick } from 'svelte'
  import { toast } from 'svelte-sonner'
  import { ask } from '../lib/confirm.svelte'
  import { pieces } from '../lib/connect'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import type { Connecting } from '../lib/operations.gen'
  import { call, OperationError } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  $effect(() => {
    document.title = t('document.title', { screen: t('connect_ai_screen.title') })
  })

  let connecting = $state<Connecting | null>(null)
  let failed = $state(false)
  call('describe_connecting', {})
    .then(found => (connecting = found))
    .catch(() => (failed = true))

  let switching = $state(false)
  let switchError = $state<string | null>(null)

  /** Turns connecting AI on or off for the whole Workspace, as a Workspace Admin. */
  async function setConnectingAi(on: boolean) {
    if (!on) {
      const sure = await ask({
        title: t('connect_ai_screen.turn_off_title'),
        message: t('connect_ai_screen.turn_off_message'),
        action: t('connect_ai_screen.turn_off'),
        destructive: true,
      })
      if (!sure) return
    }
    switching = true
    switchError = null
    try {
      await call('set_connecting_ai', { on })
      connecting = await call('describe_connecting', {})
    } catch (caught) {
      switchError = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      switching = false
    }
  }

  const CLIENTS: readonly { id: 'claude' | 'claude-code' | 'other'; label: MessageKey }[] = [
    { id: 'claude', label: 'connect_ai_screen.client_claude' },
    { id: 'claude-code', label: 'connect_ai_screen.client_claude_code' },
    { id: 'other', label: 'connect_ai_screen.client_other' },
  ]
  type Client = (typeof CLIENTS)[number]['id']

  let chosen = $state<Client>('claude')
  let tabs = $state<HTMLElement[]>([])

  /** Arrow keys move between the tabs, as in any tab list. */
  function tabKeys(event: KeyboardEvent, index: number) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    if (step === 0) return
    event.preventDefault()
    const next = (index + step + CLIENTS.length) % CLIENTS.length
    chosen = CLIENTS[next].id
    tabs[next]?.focus()
  }

  let addressField = $state<HTMLInputElement | null>(null)

  /** Shows the Token way, under the Other tab, and scrolls to it. */
  async function showTokenWay(event: MouseEvent) {
    event.preventDefault()
    chosen = 'other'
    await tick()
    document.getElementById('token-way')?.scrollIntoView({ block: 'center' })
  }

  /**
   * The clipboard is missing outside secure origins, such as Turtle on an
   * intranet over http, and may be refused. Copying the selected field still
   * works there; failing that, the address is left selected to copy by hand.
   */
  async function copy(address: string) {
    try {
      await navigator.clipboard.writeText(address)
      toast(t('connect_ai_screen.address_copied'))
      return
    } catch {
      // Tried again below, through the field.
    }
    addressField?.select()
    if (document.execCommand('copy')) toast(t('connect_ai_screen.address_copied'))
    else toast(t('connect_ai_screen.address_not_copied'))
  }
</script>

<!-- A step of the instructions: the names in `marked` show in bold, those also in `code` as code. -->
{#snippet step(key: MessageKey, marked: Record<string, string>, code: string[] = [])}
  {#each pieces(key, marked) as piece, index (index)}{#if piece.name && code.includes(piece.name)}<code>{piece.text}</code
    >{:else if piece.name}<strong>{piece.text}</strong>{:else}{piece.text}{/if}{/each}
{/snippet}

<main class="screen">
  <h1>{t('connect_ai_screen.title')}</h1>
  <p class="lede">
    {t('connect_ai_screen.lede')}
  </p>

  <!-- Notices about connecting, such as why it may not work from here, go first, above the steps. -->
  {#if failed}
    <p class="error" role="alert">{t('connect_ai_screen.load_failed')}</p>
  {:else if connecting?.turned_off}
    <section class="notice">
      <strong>{t('connect_ai_screen.turned_off_heading')}</strong>
      <p>{t('connect_ai_screen.turned_off_text')}</p>
      {#if session.member?.workspace_admin}
        <p>{t('connect_ai_screen.turned_off_admin')}</p>
      {:else}
        <p>{t('connect_ai_screen.turned_off_ask')}</p>
      {/if}
    </section>
  {:else if connecting && !connecting.mcp_address}
    <section class="notice">
      <strong>{t('connect_ai_screen.no_address_heading')}</strong>
      <p>{t('connect_ai_screen.no_address_text')}</p>
      {#if session.member?.workspace_admin}
        <p>
          {@render step(
            'connect_ai_screen.no_address_admin',
            { variable: 'TURTLE_PUBLIC_URL', example: 'https://turtle.example.org' },
            ['variable', 'example'],
          )}
        </p>
      {:else}
        <p>{t('connect_ai_screen.no_address_ask')}</p>
      {/if}
    </section>
  {/if}

  <!-- While connecting AI is off, nothing else about connecting applies. -->
  {#if connecting?.intranet_only && !connecting.turned_off}
    <section class="notice">
      <strong>{t('connect_ai_screen.intranet_heading')}</strong>
      <p>
        {t('connect_ai_screen.intranet_text')}
      </p>
      {#if connecting.mcp_address}
        <p><a href="#token-way" onclick={showTokenWay}>{t('connect_ai_screen.connect_with_token')}</a></p>
      {:else}
        <p>
          {#each pieces('connect_ai_screen.create_token', { link: t('connect_ai_screen.create_token_link') }) as piece, index (index)}{#if piece.name}<a
              href="/settings/connected-apps#for-developers"
              onclick={event => router.follow(event, '/settings/connected-apps#for-developers')}>{piece.text}</a
            >{:else}{piece.text}{/if}{/each}
        </p>
      {/if}
    </section>
  {/if}

  {#if connecting?.mcp_address && !connecting.turned_off}
    {@const address = connecting.mcp_address}
    <section class="section">
      <div class="field">
        <span id="mcp-address">{t('connect_ai_screen.mcp_address')}</span>
        <div class="controls">
          <input
            class="input grow"
            readonly
            aria-labelledby="mcp-address"
            value={address}
            bind:this={addressField}
            onfocus={event => event.currentTarget.select()}
          />
          <button type="button" class="btn" onclick={() => copy(address)}>{t('connect_ai_screen.copy')}</button>
        </div>
      </div>
    </section>

    <section class="section">
      <div class="tabs" role="tablist" aria-label={t('connect_ai_screen.ai_client')}>
        {#each CLIENTS as client, index (client.id)}
          <button
            type="button"
            role="tab"
            id="tab-{client.id}"
            aria-controls="steps-{client.id}"
            aria-selected={chosen === client.id}
            tabindex={chosen === client.id ? 0 : -1}
            bind:this={tabs[index]}
            onclick={() => (chosen = client.id)}
            onkeydown={event => tabKeys(event, index)}
          >
            {t(client.label)}
          </button>
        {/each}
      </div>

      <div class="steps" role="tabpanel" id="steps-{chosen}" aria-labelledby="tab-{chosen}">
        {#if chosen === 'claude'}
          <p class="muted">{t('connect_ai_screen.claude_intro')}</p>
          <ol>
            <li>
              {@render step('connect_ai_screen.claude_step_settings', {
                settings: t('connect_ai_screen.claude_settings'),
                connectors: t('connect_ai_screen.claude_connectors'),
              })}
            </li>
            <li>{@render step('connect_ai_screen.claude_step_add_connector', { label: t('connect_ai_screen.claude_add_connector') })}</li>
            <li>{@render step('connect_ai_screen.claude_step_name', { name: 'Turtle', add: t('connect_ai_screen.claude_add') })}</li>
            <li>{@render step('connect_ai_screen.claude_step_connect', { connect: t('connect_ai_screen.claude_connect') })}</li>
            <li>{@render step('connect_ai_screen.claude_step_allow', { allow: t('authorize_screen.allow') })}</li>
          </ol>
        {:else if chosen === 'claude-code'}
          <ol>
            <li>{t('connect_ai_screen.code_step_run')}<pre><code>{`claude mcp add --transport http turtle ${address}`}</code></pre></li>
            <li>
              {@render step('connect_ai_screen.code_step_mcp', { command: '/mcp', server: 'turtle', authenticate: 'Authenticate' }, ['command'])}
            </li>
            <li>{@render step('connect_ai_screen.code_step_allow', { allow: t('authorize_screen.allow') })}</li>
          </ol>
          <p class="muted">{t('connect_ai_screen.code_once')}</p>
        {:else}
          <ol>
            <li>{t('connect_ai_screen.other_step_add')}</li>
            <li>{@render step('connect_ai_screen.other_step_allow', { allow: t('authorize_screen.allow') })}</li>
          </ol>
          <p class="muted" id="token-way">
            {#each pieces('connect_ai_screen.token_way', { link: t('connect_ai_screen.token_way_link'), header: t('token_form.bearer_header') }) as piece, index (index)}{#if piece.name === 'header'}<code
              >{piece.text}</code
            >{:else if piece.name}<a
              href="/settings/connected-apps#for-developers"
              onclick={event => router.follow(event, '/settings/connected-apps#for-developers')}>{piece.text}</a
            >{:else}{piece.text}{/if}{/each}
          </p>
        {/if}
      </div>
    </section>
  {/if}

  {#if connecting && session.member?.workspace_admin}
    <section class="section stack">
      <h2 class="section-title">{t('connect_ai_screen.for_admins')}</h2>
      {#if connecting.turned_off}
        <p class="muted">{t('connect_ai_screen.off_text')}</p>
        <div class="controls">
          <button type="button" class="btn primary" disabled={switching} onclick={() => setConnectingAi(true)}>{t('connect_ai_screen.turn_on_button')}</button>
        </div>
      {:else}
        <p class="muted">
          {t('connect_ai_screen.on_text')}
        </p>
        <div class="controls">
          <button type="button" class="btn" disabled={switching} onclick={() => setConnectingAi(false)}>{t('connect_ai_screen.turn_off_button')}</button>
        </div>
      {/if}
      {#if switchError}
        <p class="error" role="alert">{switchError}</p>
      {/if}
    </section>
  {/if}
</main>

<style>
  .tabs {
    display: flex;
    gap: var(--space-1);
    border-bottom: var(--line) solid var(--color-line);
  }

  [role='tab'] {
    padding: var(--space-2) var(--space-3);
    border: none;
    border-bottom: var(--line-thick) solid transparent;
    margin-bottom: calc(-1 * var(--line));
    background: none;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  [role='tab']:hover {
    color: var(--color-text);
  }

  [role='tab'][aria-selected='true'] {
    border-bottom-color: var(--color-text);
    color: var(--color-text);
  }

  .steps {
    padding-top: var(--space-4);
  }

  ol {
    display: grid;
    gap: var(--space-3);
    margin: 0;
    padding-left: var(--space-6);
  }

  .steps > .muted {
    margin: var(--space-4) 0 0;
  }

  .steps > .muted:first-child {
    margin: 0 0 var(--space-4);
  }

  pre {
    margin: var(--space-2) 0 0;
    padding: var(--space-3);
    border-radius: var(--radius-m);
    background: var(--color-sunken);
    overflow-x: auto;
  }
</style>
