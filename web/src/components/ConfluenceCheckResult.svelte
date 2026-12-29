<script lang="ts">
  /*
   * What a check of a Confluence export found: how much of the space would
   * come across, what would not come across exactly and on which pages, the
   * attachments that are too large and what an import leaves in Confluence.
   */
  import { fileSize } from '../lib/attachments'
  import { contentText, needsALook, notExact } from '../lib/confluenceCheck'
  import { t } from '../lib/i18n.svelte'
  import type { Coverage } from '../lib/operations.gen'

  const { coverage }: { coverage: Coverage } = $props()

  const groups = $derived(notExact(coverage))
</script>

<ul class="summary">
  <li>{t('confluence_check.entries', { pages: coverage.pages, folders: coverage.folders, attachments: coverage.attachments })}</li>
  {#if needsALook(coverage)}
    <li>{t('confluence_check.share', { exact: coverage.exact_percent, kept: coverage.kept_percent })}</li>
    <li>{t('confluence_check.pages_to_check', { toCheck: coverage.pages - coverage.exact_pages, pages: coverage.pages })}</li>
  {:else}
    <li>{t('confluence_check.nothing_to_look_at')}</li>
  {/if}
</ul>

{#if coverage.too_large.length > 0}
  <section>
    <h3>{t('confluence_check.too_large')}</h3>
    <p class="hint">{t('confluence_check.too_large_hint', { limit: fileSize(coverage.attachment_limit_bytes) })}</p>
    <ul class="found">
      {#each coverage.too_large as file, index (index)}
        <li class="line"><span class="what">{file.file}</span><span class="hint">{fileSize(file.bytes)}</span></li>
      {/each}
    </ul>
  </section>
{/if}

{#each groups as { outcome, elements, becomes }, index (outcome)}
  <section>
    <h3>{t(`confluence_check.${outcome}`)}</h3>
    {#if becomes}
      <p>{contentText(becomes)}</p>
    {/if}
    {#if index === 0}
      <p class="hint">{t('confluence_check.pages_named_hint')}</p>
    {/if}
    <ul class="found">
      {#each elements as found (found.name)}
        <li>
          <div class="line">
            <span class="what">{contentText(found.name)}</span>
            <span class="hint">{t('confluence_check.times', { count: found.count })}</span>
          </div>
          {#if !becomes}
            <div>{contentText(found.becomes)}</div>
          {/if}
          <div class="hint">{t('confluence_check.on_pages', { pages: found.pages.join(', ') })}</div>
        </li>
      {/each}
    </ul>
  </section>
{/each}

{#if coverage.not_imported.length > 0}
  <section>
    <h3>{t('confluence_check.not_imported')}</h3>
    <p class="hint">{t('confluence_check.not_imported_hint')}</p>
    <ul class="found">
      {#each coverage.not_imported as { what, count } (what)}
        <li class="line"><span class="what">{contentText(what)}</span><span class="hint">{t('confluence_check.times', { count })}</span></li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .summary,
  .found {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .summary {
    display: grid;
    gap: var(--space-1);
  }

  section {
    display: grid;
    gap: var(--space-1);
  }

  h3 {
    margin: 0;
    font-size: var(--text-m);
    font-weight: var(--weight-strong);
  }

  .found > li {
    padding: var(--space-2) 0;
    border-bottom: var(--line) solid var(--color-line);
    overflow-wrap: anywhere;
  }

  .found > li:last-child {
    border-bottom: 0;
  }

  .line {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--space-3);
  }

  .line > .hint {
    flex: none;
  }

  .what {
    min-width: 0;
    font-weight: var(--weight-medium);
  }
</style>
