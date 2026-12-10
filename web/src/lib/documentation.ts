import { pageAddress } from './routes'

/** Where Turtle's own documentation is published: a public Turtle, so its Pages have Turtle's addresses. */
const DOCUMENTATION = 'https://docs.turtle-wiki.app'

/**
 * The "Search" Page of the documentation, which describes the search syntax.
 * Its ID alone reaches it; the title part is only decoration and is corrected
 * there if the Page is renamed. Turtle addresses have no anchors for headings,
 * so the link goes to the Page.
 */
export const SEARCH_DOCUMENTATION = DOCUMENTATION + pageAddress('6591cc00b48c90ab35723c1b32a25627', 'Search')

/** How whoever runs Turtle lets people sign in through an Identity Provider; it is not a Page of the documentation, which is for people using Turtle. */
export const IDENTITY_PROVIDER_DOCUMENTATION = 'https://github.com/turtle-wiki/turtle/blob/main/docs/oidc.md'
