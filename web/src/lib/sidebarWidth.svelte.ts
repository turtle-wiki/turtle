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

/** Sets the width, at once and for the next visit. */
export function setSidebarWidth(width: number) {
  sidebar.width = within(width)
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

/** The width a key pressed on the edge leads to, or null for a key the edge leaves alone. */
export function widthForKey(key: string, width: number): number | null {
  switch (key) {
    case 'ArrowRight':
      return within(width + STEP)
    case 'ArrowLeft':
      return within(width - STEP)
    case 'Home':
      return SIDEBAR_MIN
    case 'End':
      return SIDEBAR_MAX
    default:
      return null
  }
}
