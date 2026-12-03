<script lang="ts">
  /*
   * The values of a PDF Style, to create or edit one. Each group of values
   * is a fieldset of its own.
   */
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import type { PdfStyleLogo } from '../lib/operations.gen'
  import type { LogoChange, PdfStyleValues } from '../lib/pdfStyles'

  let {
    values,
    logo = null,
    fontFamilies,
    action,
    busy,
    onsave,
    oncancel,
  }: {
    /** What the form starts with. */
    values: PdfStyleValues
    /** The logo the PDF Style has so far. */
    logo?: PdfStyleLogo | null
    /** The font families a PDF Style may use. */
    fontFamilies: string[]
    /** The words on the button that saves. */
    action: string
    busy: boolean
    onsave: (values: PdfStyleValues, logo: LogoChange) => void
    oncancel: () => void
  } = $props()

  // The form edits its own copy; the values it was given stay as they were.
  // svelte-ignore state_referenced_locally
  let edited = $state<PdfStyleValues>({ ...values })

  // The logo changes with the other values, when the form is saved.
  let logoChange = $state<LogoChange>(null)
  let logoInput = $state<HTMLInputElement>()
  /** A chosen file, shown before it is saved. */
  let chosenUrl = $state<string | null>(null)
  $effect(() => {
    if (logoChange === null || logoChange === 'remove') return
    const url = URL.createObjectURL(logoChange.file)
    chosenUrl = url
    return () => URL.revokeObjectURL(url)
  })
  const shownLogo = $derived(logoChange === 'remove' ? null : logoChange ? chosenUrl : (logo?.url ?? null))

  function chooseLogo(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0]
    logoChange = file ? { file } : null
  }

  function removeLogo() {
    logoChange = logo ? 'remove' : null
    if (logoInput) logoInput.value = ''
  }

  // Labels are keys of the catalogue, translated where they are shown.
  const colors: [key: 'text_color' | 'heading_color' | 'accent_color', label: MessageKey, hint?: MessageKey][] = [
    ['text_color', 'pdf_style_form.text'],
    ['heading_color', 'pdf_style_form.headings'],
    ['accent_color', 'pdf_style_form.accent', 'pdf_style_form.accent_hint'],
  ]
  const fonts: [key: 'body_font' | 'heading_font' | 'code_font', label: MessageKey][] = [
    ['body_font', 'pdf_style_form.body_text'],
    ['heading_font', 'pdf_style_form.headings'],
    ['code_font', 'pdf_style_form.code'],
  ]
  const sizes: [key: 'body_size' | 'h1_size' | 'h2_size' | 'h3_size', label: MessageKey, min: number, max: number][] = [
    ['body_size', 'pdf_style_form.body_text', 8, 14],
    ['h1_size', 'pdf_style_form.chapter_titles', 10, 36],
    ['h2_size', 'pdf_style_form.headings_2', 10, 36],
    ['h3_size', 'pdf_style_form.headings_3', 10, 36],
  ]
  /** The largest logo a PDF Style takes, in MB. */
  const LOGO_MB = 2

  function submit(event: SubmitEvent) {
    event.preventDefault()
    const footer = (edited.footer_text ?? '').trim()
    onsave({ ...edited, footer_text: footer === '' ? null : footer }, logoChange)
  }
</script>

<form class="stack" onsubmit={submit}>
  <label class="field">
    <span>{t('pdf_style_form.name')}</span>
    <input class="input" required autocomplete="off" maxlength="200" bind:value={edited.name} />
  </label>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.logo')}</legend>
    {#if shownLogo}
      <img class="logo" src={shownLogo} alt={t('pdf_style_form.logo_alt')} />
    {:else}
      <p class="hint">{t('pdf_style_form.no_logo')}</p>
    {/if}
    <label class="field">
      <span>{t(shownLogo ? 'pdf_style_form.logo_replace' : 'pdf_style_form.logo_add', { megabytes: LOGO_MB })}</span>
      <input bind:this={logoInput} class="input" type="file" accept="image/png,image/jpeg,image/svg+xml" onchange={chooseLogo} />
      <small class="hint">{t('pdf_style_form.logo_hint')}</small>
    </label>
    {#if shownLogo}
      <span class="controls">
        <button type="button" class="btn" onclick={removeLogo}>{t('pdf_style_form.remove_logo')}</button>
      </span>
    {/if}
  </fieldset>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.colours')}</legend>
    <div class="row">
      {#each colors as [key, label, hint] (key)}
        <label class="field">
          <span>{t(label)}</span>
          <span class="controls">
            <input type="color" class="swatch" aria-label={t('pdf_style_form.colour', { label: t(label) })} bind:value={edited[key]} />
            <input
              class="input hex"
              aria-label={t('pdf_style_form.colour_hex', { label: t(label) })}
              required
              pattern={'#[0-9a-fA-F]{6}'}
              bind:value={edited[key]}
            />
          </span>
          {#if hint}<small class="hint">{t(hint)}</small>{/if}
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.fonts')}</legend>
    <div class="row">
      {#each fonts as [key, label] (key)}
        <label class="field">
          <span>{t(label)}</span>
          <select class="input" bind:value={edited[key]}>
            {#each fontFamilies as family (family)}
              <option value={family}>{family}</option>
            {/each}
          </select>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.sizes')}</legend>
    <div class="row">
      {#each sizes as [key, label, min, max] (key)}
        <label class="field">
          <span>{t(label)}</span>
          <input class="input number" type="number" required {min} {max} step="0.1" bind:value={edited[key]} />
          <small class="hint">{t('pdf_style_form.size_range', { min, max })}</small>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.structure')}</legend>
    <label class="check"><input type="checkbox" bind:checked={edited.cover} /> {t('pdf_style_form.cover')}</label>
    <label class="check"><input type="checkbox" bind:checked={edited.toc} /> {t('pdf_style_form.toc')}</label>
    <label class="field">
      <span>{t('pdf_style_form.toc_lists')}</span>
      <select class="input" disabled={!edited.toc} bind:value={edited.toc_depth}>
        <option value={1}>{t('pdf_style_form.toc_chapters')}</option>
        <option value={2}>{t('pdf_style_form.toc_headings')}</option>
        <option value={3}>{t('pdf_style_form.toc_two_levels')}</option>
      </select>
    </label>
  </fieldset>

  <fieldset class="choices">
    <legend>{t('pdf_style_form.footer_and_language')}</legend>
    <label class="field">
      <span>{t('pdf_style_form.footer_text')} <span class="hint">{t('pdf_style_form.footer_text_hint')}</span></span>
      <input class="input" autocomplete="off" maxlength="200" bind:value={edited.footer_text} />
    </label>
    <label class="field">
      <span>{t('pdf_style_form.pdf_language')}</span>
      <select class="input" bind:value={edited.language}>
        <option value="en">{t('pdf_style_form.pdf_language_en')}</option>
        <option value="de">{t('pdf_style_form.pdf_language_de')}</option>
      </select>
    </label>
  </fieldset>

  <div class="controls">
    <button type="submit" class="btn primary" disabled={busy}>{action}</button>
    <button type="button" class="btn" onclick={oncancel}>{t('common.cancel')}</button>
  </div>
</form>

<style>
  fieldset {
    justify-self: stretch;
  }

  .row {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--width-menu-s), 1fr));
    align-items: start;
    gap: var(--space-3);
  }

  .logo {
    max-width: calc(4 * var(--space-12));
    max-height: calc(2 * var(--space-12));
    object-fit: contain;
    object-position: left;
  }

  .swatch {
    width: var(--height-control);
    height: var(--height-control);
    padding: 0;
    border: var(--line) solid var(--color-line-strong);
    border-radius: var(--radius-m);
    background: none;
  }

  .hex {
    width: var(--width-text-style);
  }

  .number {
    width: calc(2 * var(--space-12));
  }
</style>
