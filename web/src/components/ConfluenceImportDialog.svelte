<script lang="ts">
  /*
   * Asks what an import from Confluence needs: the ZIP of the exported space
   * and, for whoever wants links to pages that are not imported to lead to
   * them in Confluence, where that Confluence is. The export does not say.
   * The ZIP can also be checked only: the dialog then stays, tells how far
   * the check is and what it found, and goes on to the import from there.
   */
  import { tick } from 'svelte'
  import { t } from '../lib/i18n.svelte'
  import { checkConfluenceExport, chooseZip, confluenceAddressProblem, type Checked, type ConfluenceSource } from '../lib/importing'
  import { OperationError } from '../lib/ops'
  import { session } from '../lib/session.svelte'
  import ConfluenceCheckResult from './ConfluenceCheckResult.svelte'

  /** An address of a Confluence, as an example. */
  const EXAMPLE_ADDRESS = 'https://example.atlassian.net/wiki'

  let dialog: HTMLDialogElement
  /** Where the import goes, by name. */
  let into = $state('')
  let file = $state.raw<File | null>(null)
  let address = $state('')
  let error = $state<string | null>(null)
  /** How far a running check is, as a sentence; null while none runs. */
  let checking = $state<string | null>(null)
  let checked = $state.raw<Checked | null>(null)
  let checkButton = $state<HTMLButtonElement>()
  let cancelButton = $state<HTMLButtonElement>()
  let result = $state<HTMLDivElement>()
  /** Ends the running check. */
  let stop: AbortController | null = null
  /** Tells whoever asked what was chosen. */
  let answer: ((source: ConfluenceSource | null) => void) | null = null

  /** Opens the dialog for an import into the place named `place`; null if the person closes it. */
  export function ask(place: string): Promise<ConfluenceSource | null> {
    into = place
    file = null
    address = ''
    error = null
    checking = null
    checked = null
    dialog.showModal()
    return new Promise(resolve => (answer = resolve))
  }

  async function choose() {
    file = (await chooseZip()) ?? file
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (file && addressIsFine()) goOn({ file, confluenceUrl: address })
  }

  /** Told here, before a large ZIP is uploaded only to be refused. */
  function addressIsFine(): boolean {
    error = confluenceAddressProblem(address)
    return error === null
  }

  /** Answers with what to import, and leaves the rest to whoever asked. */
  function goOn(source: ConfluenceSource) {
    answer?.(source)
    answer = null
    dialog.close()
  }

  /** Checks the ZIP without importing it, and shows what was found. */
  async function check() {
    if (!file || !addressIsFine()) return
    const checkedFile = file
    const running = (stop = new AbortController())
    checking = ''
    await tick()
    // What had the focus is gone, and the keyboard would be left outside the dialog's controls.
    cancelButton?.focus()
    try {
      const found = await checkConfluenceExport({ file: checkedFile, confluenceUrl: address }, stage => (checking = stage), running.signal)
      if (running.signal.aborted) return
      checking = null
      checked = found
      await tick()
      result?.focus()
    } catch (caught) {
      if (running.signal.aborted) return
      checking = null
      error = caught instanceof OperationError ? caught.message : t('importing.not_checked', { file: checkedFile.name })
      await tick()
      checkButton?.focus()
    }
  }

  /** Escape, a click beside it and Cancel all close it without importing. */
  function closed() {
    stop?.abort()
    stop = null
    answer?.(null)
    answer = null
  }
</script>

<!-- A click beside it closes only the form: it would lose a check that took a while. -->
<dialog bind:this={dialog} class:wide={checked} closedby={checking === null && !checked ? 'any' : 'closerequest'} aria-labelledby="confluence-import-title" onclose={closed}>
  {#if checked && file}
    {@const source = { file, confluenceUrl: address, uploadId: checked.uploadId }}
    <div class="dialog-body">
      <h2 id="confluence-import-title">{t('confluence_check.heading', { space: checked.coverage.space })}</h2>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div bind:this={result} class="result" role="region" aria-labelledby="confluence-import-title" tabindex="0">
        <ConfluenceCheckResult coverage={checked.coverage} />
      </div>
      <p class="hint">{t('confluence_check.nothing_created')}</p>
      <div class="dialog-actions">
        <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
        <button type="button" class="btn primary" onclick={() => goOn(source)}><span class="name">{t('confluence_import_dialog.import_into', { place: into })}</span></button>
      </div>
    </div>
  {:else if checking !== null}
    <div class="dialog-body">
      <h2 id="confluence-import-title">{t('confluence_import_dialog.checking_heading', { file: file?.name ?? '' })}</h2>
      <p class="stage">{checking}</p>
      <p class="hint">{t('confluence_import_dialog.checking_hint')}</p>
      <div class="dialog-actions">
        <button type="button" class="btn" bind:this={cancelButton} onclick={() => dialog.close()}>{t('common.cancel')}</button>
      </div>
    </div>
  {:else}
    <form class="dialog-body" novalidate onsubmit={submit}>
      <h2 id="confluence-import-title">{t('confluence_import_dialog.heading', { place: into })}</h2>
      {#if session.demo}
        <p class="demo" role="note">{t('confluence_import_dialog.demo')}</p>
      {/if}
      <div class="field">
        <span>{t('confluence_import_dialog.exported_space')}</span>
        <div class="chosen">
          <!-- svelte-ignore a11y_autofocus -->
          <button type="button" class="btn" autofocus onclick={choose}>{file ? t('confluence_import_dialog.choose_another') : t('confluence_import_dialog.choose')}</button>
          <span class="name">{file?.name ?? ''}</span>
        </div>
        <small class="hint">{t('confluence_import_dialog.zip_hint')}</small>
      </div>
      <label class="field">
        <span>{t('confluence_import_dialog.address')}</span>
        <input class="input" type="url" inputmode="url" autocomplete="off" placeholder={EXAMPLE_ADDRESS} bind:value={address} />
        <small class="hint">{t('confluence_import_dialog.address_hint')}</small>
      </label>
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <p class="hint" id="confluence-check-hint">{t('confluence_import_dialog.check_hint')}</p>
      <div class="dialog-actions">
        <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
        <button type="button" class="btn" disabled={!file} aria-describedby="confluence-check-hint" bind:this={checkButton} onclick={check}>{t('confluence_import_dialog.check')}</button>
        <button type="submit" class="btn primary" disabled={!file}>{t('confluence_import_dialog.import')}</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  h2 {
    overflow-wrap: anywhere;
  }

  .chosen {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .name {
    overflow: hidden;
    font-size: var(--text-m);
    font-weight: var(--weight-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error,
  .stage {
    font-size: var(--text-m);
  }

  .stage {
    font-variant-numeric: tabular-nums;
  }

  .demo {
    padding: var(--space-3);
    border-radius: var(--radius-m);
    background: var(--color-callout-warning-soft);
    font-size: var(--text-m);
  }

  .wide {
    width: min(var(--width-dialog-wide), var(--width-floating-max));
  }

  /* Scrolls on its own, so what to do with the result stays in sight. */
  .result {
    display: grid;
    gap: var(--space-4);
    max-height: var(--height-check-result);
    /* Room for the focus ring, which the scrolling would cut off. */
    margin: calc(-1 * var(--space-1));
    padding: var(--space-1);
    overflow-y: auto;
    border-bottom: var(--line) solid var(--color-line);
    font-size: var(--text-m);
  }

  .dialog-actions .btn {
    min-width: 0;
  }
</style>
