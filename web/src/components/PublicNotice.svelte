<script lang="ts">
  /**
   * Tells everyone signed in to a Public Turtle that anyone can read what they
   * write here, so nothing internal is written into it by mistake. It cannot
   * be dismissed.
   */
</script>

<p class="public-notice" role="note">
  This Turtle is public: anyone can read it without an account, and search engines find it. Your Personal Area stays private.
</p>

<style>
  .public-notice {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-4);
    border-bottom: var(--line) solid var(--color-line);
    background: var(--color-sunken);
    color: var(--color-text-2);
    font-size: var(--text-s);
    text-align: center;
  }
</style>
