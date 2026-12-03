<script lang="ts">
  /**
   * The language choice of the screens before signing in, kept in this
   * browser. A signed-in person chooses on their account instead, in the
   * account menu.
   */
  import { chooseBrowserLanguage, language, t } from '../lib/i18n.svelte'
  import { known, LANGUAGE_NAMES, LANGUAGES } from '../lib/language'

  function choose(event: Event) {
    chooseBrowserLanguage(known((event.currentTarget as HTMLSelectElement).value))
  }
</script>

<label class="language-choice">
  <span>{t('language.label')}</span>
  <select class="input" value={language.browser ?? ''} onchange={choose}>
    <option value="">{t('language.same_as_browser')}</option>
    {#each LANGUAGES as code (code)}
      <option value={code} lang={code}>{LANGUAGE_NAMES[code]}</option>
    {/each}
  </select>
</label>

<style>
  .language-choice {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .language-choice select {
    width: auto;
    font-size: var(--text-s);
  }
</style>
