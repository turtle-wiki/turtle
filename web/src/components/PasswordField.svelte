<script lang="ts">
  /**
   * A labelled password field with a button that shows what was typed
   * (ASVS 4.0.3 2.1.12), hidden again when its form is sent. Where an
   * account password is chosen, `meter` adds an estimate of how strong it
   * is (2.1.8), which only advises: the server decides what it accepts.
   */
  import type { MessageKey } from '../lib/i18n.svelte'
  import { t } from '../lib/i18n.svelte'
  import { passwordStrength, type PasswordStrength } from '../lib/passwordStrength'
  import Icon from './Icon.svelte'

  let {
    label,
    value = $bindable(''),
    autocomplete,
    hint,
    minlength,
    meter = false,
  }: {
    label: string
    value?: string
    /** Kept whether the password is shown or not, so password managers still fill and save it. */
    autocomplete: 'current-password' | 'new-password'
    hint?: string
    minlength?: number
    /** Shows how strong the password looks; for an account password being chosen. */
    meter?: boolean
  } = $props()

  const id = $props.id()
  let input = $state<HTMLInputElement>()
  let shown = $state(false)

  // Hidden again once the form is sent, so the password does not stay on the screen.
  $effect(() => {
    const form = input?.form
    if (!form) return
    const hide = () => (shown = false)
    form.addEventListener('submit', hide)
    return () => form.removeEventListener('submit', hide)
  })

  const strength = $derived<PasswordStrength | null>(meter && value !== '' ? passwordStrength(value) : null)

  const STRENGTH_TEXT: Record<PasswordStrength, MessageKey> = {
    too_short: 'password_field.too_short',
    weak: 'password_field.weak',
    fair: 'password_field.fair',
    strong: 'password_field.strong',
  }
  const STEPS: Record<PasswordStrength, number> = { too_short: 1, weak: 2, fair: 3, strong: 4 }
</script>

<div class="field">
  <label for="{id}-input">{label}</label>
  <div class="password">
    <input
      bind:this={input}
      id="{id}-input"
      class="input"
      type={shown ? 'text' : 'password'}
      {autocomplete}
      {minlength}
      required
      autocapitalize="off"
      spellcheck="false"
      aria-describedby={hint || meter ? `${id}-about` : undefined}
      bind:value
    />
    <button type="button" class="reveal" aria-pressed={shown} aria-controls="{id}-input" aria-label={t('password_field.show')} title={t(shown ? 'password_field.hide' : 'password_field.show')} onclick={() => (shown = !shown)}>
      <Icon name={shown ? 'eye-off' : 'eye'} />
    </button>
  </div>
  {#if hint || meter}
    <div id="{id}-about" class="about">
      {#if hint}<small class="hint">{hint}</small>{/if}
      {#if meter}
        <div class="strength" data-strength={strength}>
          <span class="steps" aria-hidden="true">
            {#each [1, 2, 3, 4] as step (step)}
              <span class="step" class:on={strength !== null && step <= STEPS[strength]}></span>
            {/each}
          </span>
          <!-- Polite: the new level is read out once typing pauses, not over each keystroke. -->
          <small class="hint" aria-live="polite">{strength ? t(STRENGTH_TEXT[strength]) : ''}</small>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .password {
    position: relative;
    display: grid;
  }

  .password > .input {
    padding-right: calc(var(--height-control) + var(--space-1));
  }

  .reveal {
    position: absolute;
    inset: 0 0 0 auto;
    display: grid;
    place-items: center;
    width: var(--height-control);
    border: 0;
    border-radius: var(--radius-m);
    background: none;
    color: var(--color-muted);
    cursor: pointer;
  }

  .reveal:hover,
  .reveal[aria-pressed='true'] {
    color: var(--color-text);
  }

  .reveal:focus-visible {
    outline: var(--ring) solid var(--color-focus);
    outline-offset: calc(-1 * var(--ring));
  }

  .about {
    display: grid;
    gap: var(--space-1);
    font-weight: var(--weight-normal);
  }

  .strength {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 1lh;
  }

  .steps {
    display: flex;
    gap: var(--space-1);
  }

  .step {
    width: var(--space-5);
    height: var(--space-1);
    border-radius: var(--radius-m);
    background: var(--color-line);
  }

  [data-strength='too_short'] .step.on,
  [data-strength='weak'] .step.on {
    background: var(--color-danger);
  }

  [data-strength='fair'] .step.on {
    background: var(--color-comment);
  }

  [data-strength='strong'] .step.on {
    background: var(--color-accent);
  }
</style>
