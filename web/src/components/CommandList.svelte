<script lang="ts">
  /*
   * What the command palette shows under its field: the commands under their
   * headings, or the choices of a command asking for one, as the options of a
   * listbox the field steers; or, while a command asks for a text, what it
   * asks for. A refusal is said here, and the palette stays open to try again.
   */
  import { t } from '../lib/i18n.svelte'
  import type { Group, Step } from '../lib/palette.svelte'

  const {
    groups,
    step,
    marked,
    error,
    filter,
    available,
    listbox,
  }: {
    groups: Group[]
    step: Step | null
    marked: number
    error: string | null
    /** What is typed in the field, for saying that nothing matches it. */
    filter: string
    /** How many commands there are here at all. */
    available: number
    /** The ID of the listbox, which the field points at; each option's ID is it and the option's position. */
    listbox: string
  } = $props()

  const empty = $derived(groups.every(group => group.options.length === 0))
</script>

{#if error}
  <p class="message error" role="alert">{error}</p>
{/if}
{#if step?.kind === 'text'}
  <p class="prompt">{step.label}</p>
  <p class="hint">{t('command_palette.hint')}</p>
{:else if empty}
  <p class="message" role="status">
    {#if step?.kind === 'choice' && step.empty && step.choices.length === 0}
      {step.empty}
    {:else if step}
      {t('search_box.nothing_matches', { query: filter.trim() })}
    {:else if available === 0}
      {t('command_palette.no_command_here')}
    {:else}
      {t('command_palette.nothing_matches', { query: filter.trim() })}
    {/if}
  </p>
{:else}
  <div class="list" id={listbox} role="listbox" aria-label={step ? step.label : t('command_palette.commands')}>
    {#each groups as group (group.key)}
      {#if group.options.length}
        <div class="group" role="group" aria-labelledby="{listbox}-{group.key}">
          <div class="heading" id="{listbox}-{group.key}" role="presentation">{group.label}</div>
          {#each group.options as option (option.key)}
            <!-- The field keeps the focus and steers the list; a click picks the option as Enter does. -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class="option"
              class:marked={option.index === marked}
              id="{listbox}-{option.index}"
              role="option"
              aria-selected={option.index === marked}
              tabindex="-1"
              onclick={option.choose}
            >
              <span class="name">{option.name}</span>
              {#if option.detail}<span class="about">{option.detail}</span>{/if}
            </div>
          {/each}
        </div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .list {
    max-height: var(--height-command-list);
    overflow-y: auto;
  }

  .group + .group {
    margin-top: var(--space-1);
    padding-top: var(--space-1);
    border-top: var(--line) solid var(--color-line);
  }

  .heading {
    overflow: hidden;
    padding: var(--space-1) var(--space-3);
    color: var(--color-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .option {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-m);
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease-out);
  }

  .option:hover,
  .option.marked {
    background: var(--color-hover);
  }

  /* A long name, such as the beginning of a Thread, gives way before it pushes the detail out of the list. */
  .name {
    overflow: hidden;
    min-width: 0;
    color: var(--color-text);
    font-size: var(--text-m);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Not "detail": base.css gives a .detail in a .list the frame of what opens under a row. */
  .about {
    overflow: hidden;
    min-width: 20%;
    color: var(--color-muted);
    font-size: var(--text-s);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .message,
  .prompt,
  .hint {
    margin: 0;
    padding: var(--space-2) var(--space-3);
  }

  .message {
    color: var(--color-muted);
  }

  .error {
    color: var(--color-danger);
  }

  .prompt {
    color: var(--color-text);
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
  }

  .hint {
    padding-top: 0;
    color: var(--color-muted);
    font-size: var(--text-s);
  }
</style>
