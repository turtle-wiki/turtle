/*
 * The Copy page menu of a Page: its Markdown as it is handed outside Turtle,
 * such as to an LLM. Turtle serves that Markdown at the Page's own address
 * with `.md` appended, to whoever may read the Page, so the menu calls no
 * operation: it reads that address, or passes it on.
 */
import { toast } from 'svelte-sonner'
import { pageAddress } from './routes'

export type CopyPageItem = 'copy-markdown' | 'copy-address' | 'view-markdown' | 'open-chatgpt' | 'open-claude'

export type Assistant = 'chatgpt' | 'claude'

type Clip = (Pick<Clipboard, 'writeText'> & Partial<Pick<Clipboard, 'write'>>) | undefined

/** The full address of a Page's Markdown. */
export function markdownAddress(page: { id: string; title: string }, origin: string = location.origin): string {
  return `${origin}${pageAddress(page.id, page.title)}.md`
}

/**
 * The items of the menu, in order. An assistant is offered only where it can
 * read the Markdown address itself, which is where no account is needed to
 * read it (`readableWithoutAccount`): in a Public Turtle, outside a Personal Area.
 */
export function copyPageItems(readableWithoutAccount: boolean): CopyPageItem[] {
  const always: CopyPageItem[] = ['copy-markdown', 'copy-address', 'view-markdown']
  return readableWithoutAccount ? [...always, 'open-chatgpt', 'open-claude'] : always
}

/** Where a chat with an assistant starts, asked to read a Page's Markdown. */
export function assistantAddress(assistant: Assistant, markdown: string): string {
  const prompt = encodeURIComponent(`Read ${markdown} so I can ask questions about it.`)
  return assistant === 'chatgpt' ? `https://chatgpt.com/?q=${prompt}` : `https://claude.ai/new?q=${prompt}`
}

/**
 * Puts a Page's Markdown on the clipboard and confirms it in a toast, or
 * says it could not. The Markdown is read first, and a browser may refuse a
 * write that comes that long after the click: Safari does. So where the
 * clipboard takes content still on its way, it is given it at the click.
 */
export async function copyMarkdown(
  page: { id: string; title: string },
  origin: string = location.origin,
  clipboard: Clip = navigator.clipboard,
  read: (address: string) => Promise<Response> = address => fetch(address),
) {
  const failed = () => toast('The Markdown could not be copied. Try again.')
  if (!clipboard) return failed()
  const markdown = read(markdownAddress(page, origin)).then(response => {
    if (!response.ok) throw new Error(`The Markdown was answered with ${response.status}.`)
    return response.text()
  })
  try {
    if (clipboard.write && typeof ClipboardItem !== 'undefined') {
      const blob = markdown.then(text => new Blob([text], { type: 'text/plain' }))
      await clipboard.write([new ClipboardItem({ 'text/plain': blob })])
    } else {
      await clipboard.writeText(await markdown)
    }
    toast('Markdown copied', { description: page.title })
  } catch {
    failed()
  }
}

/**
 * Puts the address of a Page's Markdown on the clipboard and confirms it.
 * The clipboard is missing outside secure origins and may be refused, and
 * then the toast shows the address to copy by hand.
 */
export async function copyMarkdownAddress(page: { id: string; title: string }, origin: string = location.origin, clipboard: Clip = navigator.clipboard) {
  const address = markdownAddress(page, origin)
  const failed = () => toast('The address could not be copied. Copy it from here.', { description: address })
  if (!clipboard) return failed()
  try {
    await clipboard.writeText(address)
    toast('Markdown address copied', { description: page.title })
  } catch {
    failed()
  }
}
