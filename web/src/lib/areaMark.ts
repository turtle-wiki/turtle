import type { AreaColor, AreaIcon } from './operations.gen'

/** How many colours an Area's mark can have: `--color-area-1` to `--color-area-6` in tokens.css. */
export const AREA_COLORS = 6

/**
 * The colours an Admin chooses from, in the order of `--color-area-1` to
 * `--color-area-6`, which are also the colours derived from an Area's ID.
 */
export const AREA_COLOR_NAMES = ['green', 'blue', 'sand', 'red', 'purple', 'teal'] as const satisfies readonly AreaColor[]

/**
 * The colour of an Area's mark, from 1 to `AREA_COLORS`. It comes from the
 * Area's ID, so it stays the same after a rename and is the same for everyone.
 */
export function areaColor(areaId: string): number {
  let hash = 0
  for (const char of areaId) hash = (hash * 31 + char.codePointAt(0)!) >>> 0
  return (hash % AREA_COLORS) + 1
}

/**
 * The colour an Area's mark has, from 1 to `AREA_COLORS`: the one its Admin
 * chose, else the one from its ID. A name this web app does not know counts
 * as none chosen.
 */
export function markColor(area: { id: string; color?: AreaColor | null }): number {
  const chosen = area.color ? (AREA_COLOR_NAMES as readonly string[]).indexOf(area.color) : -1
  return chosen >= 0 ? chosen + 1 : areaColor(area.id)
}

/** The letter on an Area's mark: the first character of its name that is a letter or digit, as a capital. */
export function areaInitial(name: string): string {
  const found = name.match(/[\p{L}\p{N}]/u)
  return found ? found[0].toLocaleUpperCase() : '·'
}

/**
 * The icons an Admin chooses from, in the order the picker shows them: the
 * Lucide files of these names in `src/icons/lucide`.
 */
export const AREA_ICONS = [
  'book-open', 'notebook-pen', 'library', 'file-text', 'archive', 'inbox', 'bookmark', 'newspaper',
  'briefcase', 'building-2', 'house', 'store', 'landmark', 'users', 'handshake', 'contact',
  'rocket', 'target', 'flag', 'trophy', 'star', 'heart', 'lightbulb', 'sparkles',
  'code', 'terminal', 'bug', 'server', 'database', 'cpu', 'wrench', 'settings',
  'shield', 'lock', 'key', 'scale', 'chart-column', 'chart-line', 'chart-pie', 'calculator',
  'wallet', 'receipt', 'shopping-cart', 'package', 'truck', 'megaphone', 'mail', 'message-circle',
  'calendar', 'clock', 'graduation-cap', 'flask-conical', 'stethoscope', 'palette', 'pen-tool', 'camera',
  'music', 'globe', 'map', 'compass', 'leaf', 'sun', 'coffee', 'puzzle',
  'car', 'shirt', 'ham', 'fence', 'snowflake', 'turtle',
] as const satisfies readonly AreaIcon[]

// Every icon the server offers is in the picker: a new one fails the type check until it is.
type Unlisted = Exclude<AreaIcon, (typeof AREA_ICONS)[number]>
const everyIconListed: [Unlisted] extends [never] ? true : Unlisted = true
void everyIconListed

const files = import.meta.glob<string>('../icons/lucide/*.svg', { query: '?raw', import: 'default', eager: true })

/**
 * What is inside each icon's `<svg>`, by its name: Lucide's files as they
 * are, drawn on 24 units with a stroke of 2 in the text colour.
 */
const drawings: ReadonlyMap<string, string> = new Map(
  Object.entries(files).map(([path, svg]) => [
    path.slice(path.lastIndexOf('/') + 1, -'.svg'.length),
    svg.slice(svg.indexOf('>', svg.indexOf('<svg')) + 1, svg.lastIndexOf('</svg>')).trim(),
  ]),
)

/** The icon on an Area's mark, if its Admin chose one this web app has. */
export function markIcon(area: { icon?: AreaIcon | null }): string | undefined {
  return area.icon ? drawings.get(area.icon) : undefined
}

/** The names of the icon files there are, for checking them against the palette. */
export function iconFiles(): string[] {
  return [...drawings.keys()].sort()
}
