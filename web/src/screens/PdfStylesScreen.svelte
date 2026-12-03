<script lang="ts">
  import PdfFonts from '../components/PdfFonts.svelte'
  import PdfStyleForm from '../components/PdfStyleForm.svelte'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { PdfStyle } from '../lib/operations.gen'
  import { changeLogo, newPdfStyleValues, valuesOf, type LogoChange, type PdfStyleValues } from '../lib/pdfStyles'
  import { session } from '../lib/session.svelte'

  let styles = $state.raw<PdfStyle[] | null>(null)
  let fontFamilies = $state.raw<string[]>([])
  let loadError = $state<string | null>(null)
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** What the form is open for: a new PDF Style, or the ID of the one being edited. */
  let editing = $state<'new' | string | null>(null)

  if (!session.member?.workspace_admin) {
    loadError = t('pdf_styles_screen.only_admins')
  } else {
    load().catch(() => (loadError = t('pdf_styles_screen.not_loaded')))
  }

  $effect(() => {
    document.title = t('document.title', { screen: t('pdf_styles_screen.title') })
  })

  async function load() {
    const list = await call('list_pdf_styles', {})
    styles = list.pdf_styles
    fontFamilies = list.font_families
  }

  /** Runs an operation, showing what went wrong if it fails, and loads the PDF Styles again after it. */
  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    try {
      await run()
      await load()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  function save(values: PdfStyleValues, logo: LogoChange) {
    const id = editing
    return attempt(async () => {
      if (!id) return
      const saved = id === 'new' ? await call('create_pdf_style', values) : await call('update_pdf_style', { ...values, id })
      // Created now; should the logo be refused, the form stays open on it.
      editing = saved.id
      await changeLogo(saved.id, logo)
      editing = null
    })
  }

  function open(target: 'new' | string) {
    error = null
    editing = target
  }

  async function remove(style: PdfStyle) {
    const sure = await ask({
      title: t('pdf_styles_screen.delete_title', { name: style.name }),
      message: t('pdf_styles_screen.delete_message'),
      action: t('common.delete'),
      destructive: true,
    })
    if (!sure) return
    return attempt(() => call('delete_pdf_style', { id: style.id }).then(() => undefined))
  }
</script>

<main class="screen">
  <h1>{t('pdf_styles_screen.title')}</h1>
  <p class="lede">{t('pdf_styles_screen.lede')}</p>
  {#if loadError}
    <p class="muted">{loadError}</p>
  {:else if styles !== null}
    {#if editing === 'new'}
      <section class="section">
        <h2 class="section-title">{t('pdf_styles_screen.new')}</h2>
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <PdfStyleForm values={newPdfStyleValues(styles)} {fontFamilies} action={t('pdf_styles_screen.create')} {busy} onsave={save} oncancel={() => (editing = null)} />
      </section>
    {:else}
      <div class="controls">
        <button type="button" class="btn primary" onclick={() => open('new')}>{t('pdf_styles_screen.new')}</button>
      </div>
      {#if error && editing === null}
        <p class="error section" role="alert">{error}</p>
      {/if}
    {/if}

    <ul class="list section">
      {#each styles as style (style.id)}
        <li>
          {#if editing === style.id}
            <div class="detail">
              {#if error}<p class="error" role="alert">{error}</p>{/if}
              <PdfStyleForm values={valuesOf(style)} logo={style.logo} {fontFamilies} action={t('common.save')} {busy} onsave={save} oncancel={() => (editing = null)} />
            </div>
          {:else}
            <div class="item">
              <span class="item-name">{style.name}</span>
              <small class="hint">{style.is_default ? t('pdf_styles_screen.default') : ''}</small>
            </div>
            <div class="controls">
              {#if !style.is_default}
                <button type="button" class="btn" disabled={busy} onclick={() => attempt(() => call('set_default_pdf_style', { id: style.id }).then(() => undefined))}>
                  {t('pdf_styles_screen.set_default')}
                </button>
              {/if}
              <button type="button" class="btn" disabled={busy} onclick={() => open(style.id)}>{t('pdf_styles_screen.edit')}</button>
              {#if !style.is_default}
                <button type="button" class="btn" disabled={busy} onclick={() => remove(style)}>{t('common.delete')}</button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>

    <PdfFonts onchange={() => load().catch(() => undefined)} />
  {/if}
</main>
