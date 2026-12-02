<script lang="ts">
  /*
   * Asks what an import from Confluence needs: the ZIP of the exported space
   * and, for whoever wants links to pages that are not imported to lead to
   * them in Confluence, where that Confluence is. The export does not say.
   */
  import { chooseZip, confluenceAddressProblem, type ConfluenceSource } from '../lib/importing'

  let dialog: HTMLDialogElement
  /** Where the import goes, by name. */
  let into = $state('')
  let file = $state.raw<File | null>(null)
  let address = $state('')
  let error = $state<string | null>(null)
  /** Tells whoever asked what was chosen. */
  let answer: ((source: ConfluenceSource | null) => void) | null = null

  /** Opens the dialog for an import into the place named `place`; null if the person closes it. */
  export function ask(place: string): Promise<ConfluenceSource | null> {
    into = place
    file = null
    address = ''
    error = null
    dialog.showModal()
    return new Promise(resolve => (answer = resolve))
  }

  async function choose() {
    file = (await chooseZip()) ?? file
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!file) return
    // Told here, before a large ZIP is uploaded only to be refused.
    error = confluenceAddressProblem(address)
    if (error) return
    answer?.({ file, confluenceUrl: address.trim() })
    answer = null
    dialog.close()
  }

  /** Escape, a click beside it and Cancel all close it without importing. */
  function closed() {
    answer?.(null)
    answer = null
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-labelledby="confluence-import-title" onclose={closed}>
  <form class="dialog-body" novalidate onsubmit={submit}>
    <h2 id="confluence-import-title">Import from Confluence into {into}</h2>
    <div class="field">
      <span>Exported space</span>
      <div class="chosen">
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="btn" autofocus onclick={choose}>{file ? 'Choose another ZIP…' : 'Choose ZIP…'}</button>
        <span class="name">{file?.name ?? ''}</span>
      </div>
      <small class="hint">The ZIP Confluence gives when you export a space as CSV or XML.</small>
    </div>
    <label class="field">
      <span>Address of your Confluence</span>
      <input class="input" type="url" inputmode="url" autocomplete="off" placeholder="https://example.atlassian.net/wiki" bind:value={address} />
      <small class="hint">
        Optional. With it, a link to a page that is not imported leads to that page in Confluence, and becomes a Page link once that page's space is imported too. Without it, such a link keeps only its text for good.
      </small>
    </label>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="dialog-actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn primary" disabled={!file}>Import</button>
    </div>
  </form>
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

  .error {
    font-size: var(--text-m);
  }
</style>
