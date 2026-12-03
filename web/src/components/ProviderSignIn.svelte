<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { OfferedProvider } from '../lib/operations.gen'
  import { providerStartAddress } from '../lib/providerSignIn'

  /** Sends the browser to sign in through the Identity Provider, and says why the last try did not work, if it did not. */
  const {
    provider,
    returnTo,
    problem = null,
    primary = true,
  }: {
    provider: OfferedProvider
    /** The path to land on after signing in. */
    returnTo: string
    problem?: string | null
    /** Gives the button the main look, when it is the main way in. */
    primary?: boolean
  } = $props()
</script>

<section class="stack provider-sign-in" aria-label={t('provider_sign_in.sign_in_with', { provider: provider.name })}>
  {#if problem}
    <p class="error" role="alert">{problem}</p>
  {/if}
  <a class="btn" class:primary href={providerStartAddress(provider, returnTo)}>{t('provider_sign_in.sign_in_with', { provider: provider.name })}</a>
</section>

<style>
  .provider-sign-in {
    padding-bottom: var(--space-6);
    border-bottom: var(--line) solid var(--color-line);
  }

  .provider-sign-in .btn {
    justify-content: center;
    text-decoration: none;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
