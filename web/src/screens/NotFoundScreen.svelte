<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import { router } from '../lib/router.svelte'

  function goHome(event: MouseEvent) {
    event.preventDefault()
    router.navigate('/')
  }

  $effect(() => {
    document.title = t('document.title', { screen: t('not_found.title') })
  })
</script>

<main>
  <h1>{t('not_found.heading')}</h1>
  <p>{t('not_found.text')}</p>
  <a href="/" onclick={goHome}>{t('not_found.home')}</a>
</main>

<style>
  main {
    max-width: var(--width-editor);
    margin: 0 auto;
    padding: var(--space-6) var(--space-4);
  }

  h1 {
    line-height: var(--leading-tight);
  }

  p {
    color: var(--color-muted);
  }
</style>
