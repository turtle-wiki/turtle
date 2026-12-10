<script lang="ts">
  /*
   * The language Turtle is shown in for the signed-in person, kept on their
   * account, and its appearance, kept in this browser. The menu under their
   * name offers the appearance too, since it is switched often.
   */
  import { APPEARANCES, appearance, chooseAppearance } from '../lib/appearance.svelte'
  import { language, t } from '../lib/i18n.svelte'
  import { LANGUAGE_NAMES, LANGUAGES, type Language } from '../lib/language'
  import { session } from '../lib/session.svelte'
  import { reportFailure } from '../lib/toasts'

  let saving = $state(false)
  /** Counts choices not saved: the radios are drawn again, so they show the saved one, not the one clicked. */
  let notSaved = $state(0)

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.language') })
  })

  async function chooseLanguage(choice: Language | null) {
    saving = true
    try {
      await session.chooseLanguage(choice)
    } catch (caught) {
      notSaved += 1
      reportFailure(caught, t('language.not_saved'))
    } finally {
      saving = false
    }
  }
</script>

<main class="screen">
  <h1>{t('settings.language')}</h1>
  <p class="lede">{t('settings.language_lede')}</p>

  <fieldset class="choices">
    <legend>{t('language.label')}</legend>
    {#key notSaved}
      {#each [null, ...LANGUAGES] as choice (choice)}
        <label class="check" lang={choice ?? undefined}>
          <input
            type="radio"
            name="language"
            checked={language.account === choice}
            disabled={saving}
            onchange={() => chooseLanguage(choice)}
          />
          {choice ? LANGUAGE_NAMES[choice] : t('language.same_as_browser')}
        </label>
      {/each}
    {/key}
  </fieldset>

  <fieldset class="choices">
    <legend>{t('sidebar.appearance')}</legend>
    {#each APPEARANCES as { value, label } (value)}
      <label class="check">
        <input type="radio" name="appearance" checked={appearance.choice === value} onchange={() => chooseAppearance(value)} />
        {t(label)}
      </label>
    {/each}
    <small class="hint">{t('settings.appearance_hint')}</small>
  </fieldset>
</main>

<style>
  .choices + .choices {
    margin-top: var(--space-6);
  }
</style>
