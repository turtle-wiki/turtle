/*
 * View state that is not data: which Areas are open in the sidebar, which
 * Entries are unfolded, and whether the drawer is out. It changes nothing in
 * the Workspace, so it needs no operation, and it lives outside the screens,
 * so it survives moving between them.
 */
import { SvelteMap, SvelteSet } from 'svelte/reactivity'

export const ui = $state({
  /** The open Page and the Area it is in, once the Page screen has read it; the sidebar can show another Area meanwhile. */
  openPage: null as { id: string; areaId: string } | null,
  /** The sidebar as a drawer over the screen, on a narrow window. */
  drawerOpen: false,
  /** The row being dragged in the sidebar and the Area it is in, so another Area's tree can take it. */
  dragging: null as { id: string; title: string; areaId: string } | null,
})

/** How long a drag holds still over a folded row or a closed Area before it opens, so a deep place can be reached. */
export const OPEN_WHILE_DRAGGING_MS = 600

/*
 * An Area's tree opens folded, so a large one starts as an overview. What
 * someone unfolds is kept in this browser, one list per Area: what is kept is
 * the unfolded Entries, so a new Folder starts folded and an Area nobody
 * touched needs nothing written.
 */
const KEY = 'turtle.unfolded.'
const NOTHING: ReadonlySet<string> = new Set()

/*
 * Everything kept is read once, here. A set made later, while the sidebar is
 * drawn, would belong to the derived that made it, which then would not see
 * it change; so an Area gets its set on its first unfold, which is never
 * part of drawing.
 */
const unfoldedIn = new SvelteMap<string, SvelteSet<string>>(
  storedKeys()
    .filter(key => key.startsWith(KEY))
    .map(key => [key.slice(KEY.length), new SvelteSet(kept(key))] as const)
    .filter(([, unfolded]) => unfolded.size > 0),
)

function storedKeys(): string[] {
  try {
    return Array.from({ length: localStorage.length }, (_, index) => localStorage.key(index) ?? '')
  } catch {
    return []
  }
}

function kept(key: string): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(key) ?? '[]')
    return Array.isArray(value) ? value.filter(id => typeof id === 'string') : []
  } catch {
    // Something unreadable counts as nothing unfolded.
    return []
  }
}

function keep(areaId: string, unfolded: ReadonlySet<string>) {
  try {
    if (unfolded.size === 0) localStorage.removeItem(KEY + areaId)
    else localStorage.setItem(KEY + areaId, JSON.stringify([...unfolded]))
  } catch {
    // It still holds while the page is open.
  }
}

/** Which Entries of each Area are unfolded in the sidebar; any other Entry is folded. */
export const folding = {
  /** The Entries of an Area that are unfolded. */
  unfolded(areaId: string): ReadonlySet<string> {
    return unfoldedIn.get(areaId) ?? NOTHING
  },
  unfold(areaId: string, ids: Iterable<string>) {
    const adding = [...ids].filter(id => !this.unfolded(areaId).has(id))
    if (adding.length === 0) return
    let unfolded = unfoldedIn.get(areaId)
    if (!unfolded) unfoldedIn.set(areaId, (unfolded = new SvelteSet()))
    for (const id of adding) unfolded.add(id)
    keep(areaId, unfolded)
  },
  fold(areaId: string, ids: Iterable<string>) {
    const unfolded = unfoldedIn.get(areaId)
    if (!unfolded) return
    const before = unfolded.size
    for (const id of ids) unfolded.delete(id)
    if (unfolded.size !== before) keep(areaId, unfolded)
  },
  toggle(areaId: string, id: string) {
    if (this.unfolded(areaId).has(id)) this.fold(areaId, [id])
    else this.unfold(areaId, [id])
  },
  /** Drops what is no longer in the Area, such as a deleted Entry, so the kept list does not grow without end. */
  keepOnly(areaId: string, present: Iterable<string>) {
    const still = new Set(present)
    this.fold(areaId, [...this.unfolded(areaId)].filter(id => !still.has(id)))
  },
}

/*
 * The Areas whose trees the sidebar shows, as many as someone opened; kept in
 * this browser. Made when the module loads, like the sets above, so the
 * sidebar sees it change.
 */
const OPEN_AREAS = 'turtle.openAreas'
const openSet = new SvelteSet(kept(OPEN_AREAS))

function keepOpen() {
  try {
    if (openSet.size === 0) localStorage.removeItem(OPEN_AREAS)
    else localStorage.setItem(OPEN_AREAS, JSON.stringify([...openSet]))
  } catch {
    // It still holds while the page is open.
  }
}

/** The Areas open in the sidebar. A screen of an Area or of its Page opens that one and leaves the others as they are. */
export const openAreas = {
  has(areaId: string): boolean {
    return openSet.has(areaId)
  },
  get size(): number {
    return openSet.size
  },
  open(areaId: string) {
    if (openSet.has(areaId)) return
    openSet.add(areaId)
    keepOpen()
  },
  close(areaId: string) {
    if (openSet.delete(areaId)) keepOpen()
  },
  toggle(areaId: string) {
    if (openSet.has(areaId)) this.close(areaId)
    else this.open(areaId)
  },
  closeOthers(areaId: string) {
    openSet.clear()
    openSet.add(areaId)
    keepOpen()
  },
  /** Drops Areas the person can no longer read, once the list of Areas is known. */
  keepOnly(areaIds: Iterable<string>) {
    const still = new Set(areaIds)
    const gone = [...openSet].filter(id => !still.has(id))
    for (const id of gone) openSet.delete(id)
    if (gone.length > 0) keepOpen()
  },
  /** Every open Area, to fetch their trees. */
  ids(): string[] {
    return [...openSet]
  },
}
