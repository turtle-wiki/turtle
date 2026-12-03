<script lang="ts">
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { addableMembers, deleteGroupMessage, filledByHand, memberCount, tieGroupMessage, withGroup } from '../lib/groups'
  import { call, OperationError } from '../lib/ops'
  import type { Group, MemberEntry } from '../lib/operations.gen'

  let groups = $state.raw<Group[] | null>(null)
  /** Every Member and Guest, to choose whom to put in a Group. */
  let members = $state.raw<MemberEntry[]>([])
  let loadError = $state<string | null>(null)
  let name = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** The Group whose Members are open, if any. */
  let open = $state<string | null>(null)
  /** The Group being renamed, with the name typed so far. */
  let renaming = $state<{ id: string; name: string } | null>(null)
  /** The Member chosen to put in the open Group. */
  let adding = $state('')
  /** The Identity Provider a Group can be tied to, when it sends people's groups. */
  let provider = $state<string | null>(null)
  /** The Group being tied to the provider, with its name or ID for the group typed so far. */
  let tying = $state<{ id: string; value: string } | null>(null)

  Promise.all([call('list_groups', {}), call('list_members', {})])
    .then(([groupList, memberList]) => {
      groups = groupList.groups
      provider = groupList.identity_provider ?? null
      members = memberList.members
    })
    .catch(caught => {
      loadError =
        caught instanceof OperationError && caught.kind === 'not_permitted'
          ? t('groups_screen.not_permitted')
          : t('groups_screen.load_failed')
    })

  $effect(() => {
    document.title = t('document.title', { screen: t('groups_screen.heading') })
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

  function changed(group: Group) {
    groups = withGroup(groups ?? [], group)
  }

  function toggle(group: Group) {
    open = open === group.id ? null : group.id
    adding = ''
  }

  function create(event: SubmitEvent) {
    event.preventDefault()
    return attempt(async () => {
      const group = await call('create_group', { name })
      changed(group)
      name = ''
      open = group.id
      adding = ''
    })
  }

  function rename(event: SubmitEvent) {
    event.preventDefault()
    const target = renaming
    if (!target) return
    return attempt(async () => {
      changed(await call('rename_group', target))
      renaming = null
    })
  }

  async function remove(group: Group) {
    const sure = await ask({
      title: t('groups_screen.delete_title', { name: group.name }),
      message: deleteGroupMessage(group),
      action: t('common.delete'),
      destructive: true,
    })
    if (!sure) return
    return attempt(async () => {
      await call('delete_group', { id: group.id })
      groups = (groups ?? []).filter(known => known.id !== group.id)
      if (open === group.id) open = null
    })
  }

  function add(event: SubmitEvent, group: Group) {
    event.preventDefault()
    if (!adding) return
    return attempt(async () => {
      changed(await call('add_group_member', { group_id: group.id, member_id: adding }))
      adding = ''
    })
  }

  async function tie(event: SubmitEvent, group: Group) {
    event.preventDefault()
    const target = tying
    if (!target || !provider) return
    const sure = await ask({
      title: t('groups_screen.tie_title', { name: group.name, provider }),
      message: tieGroupMessage(group, provider),
      action: t('groups_screen.tie'),
    })
    if (!sure) return
    return attempt(async () => {
      changed(await call('tie_group', { id: group.id, provider_group: target.value }))
      tying = null
    })
  }

  function untie(group: Group) {
    return attempt(async () => changed(await call('tie_group', { id: group.id, provider_group: null })))
  }

  function takeOut(group: Group, member_id: string) {
    return attempt(async () => changed(await call('remove_group_member', { group_id: group.id, member_id })))
  }
</script>

<main class="screen">
  <h1>{t('groups_screen.heading')}</h1>
  <p class="lede">{t('groups_screen.intro')}</p>
  {#if loadError}
    <p class="muted">{loadError}</p>
  {:else if groups !== null}
    <form class="controls" onsubmit={create}>
      <input class="input grow" aria-label={t('groups_screen.new_name_label')} placeholder={t('groups_screen.new_name_placeholder')} required autocomplete="off" bind:value={name} />
      <button type="submit" class="btn primary" disabled={busy}>{t('groups_screen.create')}</button>
    </form>

    {#if error}
      <p class="error section" role="alert">{error}</p>
    {/if}

    {#if groups.length === 0}
      <p class="muted section">{t('groups_screen.none')}</p>
    {:else}
      <ul class="list section">
        {#each groups as group (group.id)}
          <li>
            {#if renaming?.id === group.id}
              <form class="controls" onsubmit={rename}>
                <input class="input grow" aria-label={t('groups_screen.rename_label', { name: group.name })} required autocomplete="off" bind:value={renaming.name} />
                <button type="submit" class="btn primary" disabled={busy}>{t('common.save')}</button>
                <button type="button" class="btn" onclick={() => (renaming = null)}>{t('common.cancel')}</button>
              </form>
            {:else if tying?.id === group.id}
              <form class="controls" onsubmit={event => tie(event, group)}>
                <input
                  class="input grow"
                  aria-label={t('groups_screen.provider_group_label', { provider: provider ?? '', name: group.name })}
                  placeholder={t('groups_screen.provider_group_placeholder', { provider: provider ?? '' })}
                  required
                  autocomplete="off"
                  bind:value={tying.value}
                />
                <button type="submit" class="btn primary" disabled={busy}>{t('groups_screen.tie')}</button>
                <button type="button" class="btn" onclick={() => (tying = null)}>{t('common.cancel')}</button>
              </form>
            {:else}
              <div class="item">
                <span class="item-name">{group.name}</span>
                <small class="hint">{memberCount(group)}</small>
                {#if !filledByHand(group)}
                  <small class="hint">
                    {provider
                      ? t('groups_screen.from_provider', { provider, provider_group: group.provider_group ?? '' })
                      : t('groups_screen.from_identity_provider', { provider_group: group.provider_group ?? '' })}
                  </small>
                {/if}
              </div>
              <div class="controls">
                <button type="button" class="btn" aria-expanded={open === group.id} onclick={() => toggle(group)}>{t('groups_screen.members')}</button>
                <button type="button" class="btn" disabled={busy} onclick={() => (renaming = { id: group.id, name: group.name })}>{t('common.rename')}</button>
                {#if !filledByHand(group)}
                  <button type="button" class="btn" disabled={busy} onclick={() => untie(group)}>{t('groups_screen.untie')}</button>
                {:else if provider}
                  <button type="button" class="btn" disabled={busy} onclick={() => (tying = { id: group.id, value: '' })}>{t('groups_screen.tie_to', { provider })}</button>
                {/if}
                <button type="button" class="btn" disabled={busy} onclick={() => remove(group)}>{t('common.delete')}</button>
              </div>
            {/if}
            {#if open === group.id}
              {@const addable = addableMembers(group, members)}
              <div class="detail stack">
                {#if !filledByHand(group)}
                  <p class="muted">
                    {provider ? t('groups_screen.members_from_provider', { provider }) : t('groups_screen.members_from_identity_provider')}
                  </p>
                {/if}
                {#if group.members.length === 0}
                  <p class="muted">{t('groups_screen.empty')}</p>
                {:else}
                  <ul class="list">
                    {#each group.members as member (member.id)}
                      <li class:inactive={!member.active}>
                        <div class="item">
                          <span class="item-name">{member.name}</span>
                          {#if !member.active}
                            <small class="hint">{t('groups_screen.deactivated')}</small>
                          {/if}
                        </div>
                        {#if filledByHand(group)}
                          <button type="button" class="btn" disabled={busy} onclick={() => takeOut(group, member.id)}>{t('common.remove')}</button>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                {/if}
                {#if addable.length > 0 && filledByHand(group)}
                  <form class="controls" onsubmit={event => add(event, group)}>
                    <select class="input grow" aria-label={t('groups_screen.add_label', { name: group.name })} bind:value={adding}>
                      <option value="" disabled>{t('groups_screen.choose_member')}</option>
                      {#each addable as member (member.id)}
                        <option value={member.id}>{member.name}</option>
                      {/each}
                    </select>
                    <button type="submit" class="btn primary" disabled={busy || !adding}>{t('groups_screen.add')}</button>
                  </form>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</main>
