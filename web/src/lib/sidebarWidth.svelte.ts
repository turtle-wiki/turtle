/*
 * How wide the sidebar is on a wide window, as the person dragged its edge.
 * Like the appearance, it is view state kept in this browser, not in the
 * Workspace. The drawer of a narrow window keeps its own width.
 */

export const SIDEBAR_DEFAULT = 280
export const SIDEBAR_MIN = 200
export const SIDEBAR_MAX = 480

/** How far one press of an arrow key moves the edge. */
const STEP = 16

const KEY = 'turtle-sidebar-width'

const within = (width: number) => Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(width)))

function kept(): number {
  try {
    const value = Number.parseInt(localStorage.getItem(KEY) ?? '', 10)
    if (Number.isFinite(value)) return within(value)
  } catch {
    // Without storage nothing was kept.
  }
  return SIDEBAR_DEFAULT
}

export const sidebar = $state({ width: kept() })

/**
 * Shows the width without keeping it, for each step of a drag: storage is
 * written synchronously, so the drag keeps it once, when it ends.
 */
export function showSidebarWidth(width: number) {
  sidebar.width = within(width)
}

/** Sets the width, at once and for the next visit. */
export function setSidebarWidth(width: number) {
  showSidebarWidth(width)
  try {
    if (sidebar.width === SIDEBAR_DEFAULT) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, String(sidebar.width))
  } catch {
    // It still holds while the page is open.
  }
}

export function resetSidebarWidth() {
  setSidebarWidth(SIDEBAR_DEFAULT)
}

/**
 * The widest the sidebar is shown in a window this wide: never more than half
 * of it (`--width-side-max`), so the edge stops where the column does.
 */
export function widest(windowWidth: number): number {
  return Math.max(SIDEBAR_MIN, Math.min(SIDEBAR_MAX, Math.floor(windowWidth / 2)))
}

/**
 * The width a key pressed on the edge leads to, up to `max`, or null for a key
 * the edge leaves alone.
 */
export function widthForKey(key: string, width: number, max = SIDEBAR_MAX): number | null {
  switch (key) {
    case 'ArrowRight':
      return Math.min(max, within(width + STEP))
    case 'ArrowLeft':
      return Math.min(max, within(width - STEP))
    case 'Home':
      return SIDEBAR_MIN
    case 'End':
      return max
    default:
      return null
  }
}
