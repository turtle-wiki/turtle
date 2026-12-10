<!--
  @component
  The edge between the sidebar and the screen on a wide window: dragged, or
  moved with the arrow keys, it sets how wide the sidebar is; a double click
  goes back to the default. Placed inside the sidebar's column, on its right.
-->
<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import { SIDEBAR_MIN, resetSidebarWidth, setSidebarWidth, showSidebarWidth, sidebar, widest, widthForKey } from '../lib/sidebarWidth.svelte'

  let windowWidth = $state(window.innerWidth)
  /** The widest the column is in this window, and the width it has now. */
  const max = $derived(widest(windowWidth))
  const shown = $derived(Math.min(sidebar.width, max))

  /** Where the drag started: the pointer's x and the width it started from. */
  let drag = $state<{ x: number; width: number } | null>(null)

  function start(event: PointerEvent) {
    if (event.button !== 0) return
    event.preventDefault()
    ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
    drag = { x: event.clientX, width: shown }
  }

  function move(event: PointerEvent) {
    if (drag) showSidebarWidth(Math.min(max, drag.width + event.clientX - drag.x))
  }

  function end() {
    if (drag) setSidebarWidth(sidebar.width)
    drag = null
  }

  function keys(event: KeyboardEvent) {
    const width = widthForKey(event.key, shown, max)
    if (width === null) return
    event.preventDefault()
    setSidebarWidth(width)
  }
</script>

<svelte:window bind:innerWidth={windowWidth} />

<!-- A focusable separator is a widget: its value changes with the keys and the pointer. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="edge"
  class:dragging={drag !== null}
  role="separator"
  tabindex="0"
  aria-orientation="vertical"
  aria-label={t('app.sidebar_width')}
  aria-valuemin={SIDEBAR_MIN}
  aria-valuemax={max}
  aria-valuenow={shown}
  title={t('app.sidebar_width_hint')}
  onpointerdown={start}
  onpointermove={move}
  onpointerup={end}
  onpointercancel={end}
  onlostpointercapture={end}
  ondblclick={resetSidebarWidth}
  onkeydown={keys}
></div>

<style>
  /* Wider than the line it shows, so it is easy to catch, and straddling the sidebar's border. */
  .edge {
    position: absolute;
    top: 0;
    right: calc(-1 * var(--space-1));
    bottom: 0;
    z-index: 1;
    width: var(--space-2);
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }

  .edge::after {
    content: '';
    position: absolute;
    inset: 0 auto 0 calc(50% - var(--line));
    width: var(--line-thick);
    background: transparent;
    transition: background var(--dur-fast);
  }

  .edge:hover::after,
  .edge:focus-visible::after,
  .dragging::after {
    background: var(--color-focus);
  }

  /* On a narrow window the sidebar is a drawer of its own width. */
  @media (max-width: 800px) {
    .edge {
      display: none;
    }
  }
</style>
