<script lang="ts">
  /*
   * Asks whom to mention: the Members and Guests the writer may see, found by
   * name or email. Used where typing `@` mentions someone, in the editor and
   * in a Comment.
   */
  import { t } from '../lib/i18n.svelte'
  import { choices } from '../lib/mention'
  import type { Profile } from '../lib/operations.gen'
  import { call } from '../lib/ops'
  import ProfilePicture from './ProfilePicture.svelte'

  const {
    onchoose,
    onclose,
  }: {
    /** Called with the person chosen, once the picker has closed. */
    onchoose: (person: Profile) => void
    /** Called whenever the picker closes, chosen or not. */
    onclose: () => void
  } = $props()
  /** Each picker's own, since the editor and every Comment field have one. */
  const uid = $props.id()
  const queryId = `mention-query-${uid}`

  let dialog = $state<HTMLDialogElement>()
  let query = $state('')
  let people = $state.raw<Profile[] | null>(null)
  let failed = $state(false)

  const offered = $derived(people ? choices(people, query) : [])

  /** Opens the picker, empty. */
  export function open() {
    query = ''
    dialog?.showModal()
    void load()
  }

  /** Asked afresh each time, so someone who just joined can be mentioned. */
  async function load() {
    failed = false
    try {
      people = (await call('list_profiles', {})).profiles
    } catch {
      failed = true
    }
  }

  function choose(person: Profile) {
    dialog?.close()
    onchoose(person)
  }

  /** Enter takes the best match. */
  function chooseFirst(event: SubmitEvent) {
    event.preventDefault()
    if (offered[0]) choose(offered[0])
  }
</script>

<dialog bind:this={dialog} closedby="any" {onclose}>
  <form onsubmit={chooseFirst}>
    <label for={queryId}>{t('mention_picker.heading')}</label>
    <!-- svelte-ignore a11y_autofocus -->
    <input id={queryId} type="search" bind:value={query} autofocus autocomplete="off" placeholder={t('mention_picker.search_placeholder')} />
    {#if failed}
      <p class="note" role="alert">{t('mention_picker.load_failed')}</p>
    {:else if people && offered.length === 0}
      <p class="note">{t('mention_picker.no_match', { query })}</p>
    {:else if offered.length > 0}
      <ul class="people" aria-label={t('mention_picker.matching')}>
        {#each offered as person (person.id)}
          <li>
            <button type="button" class="person" onclick={() => choose(person)}>
              <ProfilePicture name={person.name} size={24} picture={person.picture} />
              <span class="name">{person.name}</span>
              <span class="email">{person.email}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="actions">
      <button type="button" class="btn" onclick={() => dialog?.close()}>{t('common.cancel')}</button>
    </div>
  </form>
</dialog>

<style>
  form {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-4);
  }

  label {
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .people {
    display: grid;
    gap: var(--space-half);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .person {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: var(--space-2);
    align-items: center;
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    text-align: left;
    transition: background var(--dur-fast) var(--ease-out);
  }

  .person :global(.profile-picture) {
    grid-row: span 2;
  }

  .person:hover,
  .person:focus-visible {
    background: var(--color-hover);
  }

  .name {
    font-weight: var(--weight-medium);
  }

  .email {
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }
</style>
