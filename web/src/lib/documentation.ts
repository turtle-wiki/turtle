import { pageAddress } from './routes'

/** Turtle's documentation is itself a public Turtle. */
const DOCUMENTATION = 'https://docs.turtle-wiki.app'

/**
 * The documentation Page "Search", which describes what a query can say. Its
 * address is built like any Page's: the ID finds it, so the readable part may
 * go out of date when the Page is renamed. Turtle has no addresses for a
 * section of a Page, so the link leads to the Page.
 */
export const SEARCH_DOCUMENTATION = DOCUMENTATION + pageAddress('6591cc00b48c90ab35723c1b32a25627', 'Search')
