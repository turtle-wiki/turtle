import type { Backlink } from './operations.gen'
import { pageAddress } from './routes'

/** A Backlink as the section "Linked from" lists it. */
export type ListedBacklink = {
  id: string
  title: string
  /** Where following it leads. */
  address: string
  /** The name of the linking Page's Area, given only where it is not the Area of the Page being read. */
  areaName: string | null
  /** Whether the link is in a Comment and in none of the Page's content, so the reader knows where to look. */
  inComment: boolean
}

/** The Backlinks of a Page in `areaId`, in the order the server gives them. */
export function listed(backlinks: Backlink[], areaId: string): ListedBacklink[] {
  return backlinks.map(backlink => ({
    id: backlink.id,
    title: backlink.title,
    address: pageAddress(backlink.id, backlink.title),
    areaName: backlink.area.id === areaId ? null : backlink.area.name,
    inComment: backlink.only_in_comments,
  }))
}
