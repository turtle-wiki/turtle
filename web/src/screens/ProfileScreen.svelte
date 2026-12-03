<script lang="ts">
  /*
   * The Profile of a Member or Guest: their picture or initials, name and
   * email, and whether they are a Guest or a Workspace Admin. Someone the
   * person may not see looks like someone who does not exist. The person
   * chooses their own picture here, and a Workspace Admin may remove it.
   */
  import { untrack } from 'svelte'
  import ProfilePicture from '../components/ProfilePicture.svelte'
  import { base64Of } from '../lib/attachments'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Profile } from '../lib/operations.gen'
  import { pictureChanges, standing } from '../lib/profile'
  import { router } from '../lib/router.svelte'
  import { profileAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'
  import { reportFailure } from '../lib/toasts'
  import NotFoundScreen from './NotFoundScreen.svelte'

  // The screen is created anew for every Profile, so the ID never changes underneath it.
  const props: { id: string } = $props()
  const id = untrack(() => props.id)

  let profile = $state.raw<Profile | null>(null)
  let missing = $state(false)
  let loadFailed = $state(false)

  call('get_profile', { id }).then(
    found => (profile = found),
    caught => {
      if (caught instanceof OperationError && caught.kind === 'not_found') missing = true
      else loadFailed = true
    },
  )

  const role = $derived(profile && standing(profile))
  const changes = $derived(profile ? pictureChanges(profile, session.member ?? null) : { choose: false, remove: false })
  let busy = $state(false)
  let picker = $state<HTMLInputElement>()

  async function chosen() {
    const file = picker?.files?.[0]
    // Cleared, so choosing the same file again uploads it again.
    if (picker) picker.value = ''
    if (!file) return
    busy = true
    try {
      const content = base64Of(new Uint8Array(await file.arrayBuffer()))
      profile = await call('set_profile_picture', { content })
    } catch (caught) {
      reportFailure(caught, t('profile_screen.upload_failed'))
    } finally {
      busy = false
    }
  }

  async function removePicture() {
    if (!profile) return
    if (profile.id !== session.member?.id) {
      const sure = await ask({
        title: t('profile_screen.remove_title', { name: profile.name }),
        message: t('profile_screen.remove_message'),
        action: t('common.remove'),
        destructive: true,
      })
      if (!sure) return
    }
    busy = true
    try {
      profile = await call('remove_profile_picture', { id: profile.id })
    } catch (caught) {
      reportFailure(caught, t('profile_screen.remove_failed'))
    } finally {
      busy = false
    }
  }

  $effect(() => {
    if (!profile) return
    document.title = t('document.title', { screen: profile.name })
    // An address with an outdated or missing name is corrected in place (ADR-0007).
    const address = profileAddress(profile.id, profile.name)
    if (location.pathname !== address) router.replace(address)
  })
</script>

{#if missing}
  <NotFoundScreen />
{:else}
  <main>
    {#if loadFailed}
      <p class="sub">{t('profile_screen.load_failed')}</p>
    {:else if profile}
      <div class="head">
        <ProfilePicture name={profile.name} size={72} picture={profile.picture} />
        <div>
          <h1>{profile.name}</h1>
          {#if role || !profile.active}
            <p class="roles">
              {#if role}<span class="role">{role}</span>{/if}
              {#if !profile.active}<span class="role">{t('profile_screen.deactivated')}</span>{/if}
            </p>
          {/if}
        </div>
      </div>
      {#if changes.choose || changes.remove}
        <div class="picture-controls">
          {#if changes.choose}
            <input
              class="visually-hidden"
              type="file"
              accept="image/png,image/jpeg,image/gif,image/webp"
              tabindex="-1"
              bind:this={picker}
              onchange={chosen}
            />
            <button type="button" class="btn" disabled={busy} onclick={() => picker?.click()}>
              {profile.picture ? t('profile_screen.replace_picture') : t('profile_screen.choose_picture')}
            </button>
          {/if}
          {#if changes.remove}
            <button type="button" class="btn" disabled={busy} onclick={removePicture}>{t('profile_screen.remove_picture')}</button>
          {/if}
        </div>
      {/if}
      <dl>
        <dt>{t('profile_screen.email')}</dt>
        <dd><a href="mailto:{profile.email}">{profile.email}</a></dd>
      </dl>
      {#if !profile.active}
        <p class="sub">{t('profile_screen.deactivated_notice', { name: profile.name })}</p>
      {/if}
    {/if}
  </main>
{/if}

<style>
  main {
    max-width: var(--width-editor);
    margin: 0 auto;
    padding: var(--space-6) var(--space-4);
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-6);
  }

  h1 {
    margin: 0;
    line-height: var(--leading-tight);
    overflow-wrap: anywhere;
  }

  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: var(--space-2) 0 0;
  }

  .role {
    padding: var(--space-half) var(--space-2);
    border: var(--space-hair) solid var(--color-line);
    border-radius: var(--radius-round);
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .picture-controls {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-bottom: var(--space-6);
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--space-2) var(--space-4);
    margin: 0;
  }

  dt {
    color: var(--color-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .sub {
    color: var(--color-muted);
  }
</style>
