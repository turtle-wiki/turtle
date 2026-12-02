import { beforeEach, expect, test, vi } from 'vitest'
import { assistantAddress, copyMarkdown, copyMarkdownAddress, copyPageItems, markdownAddress } from './copyPage'

const toast = vi.hoisted(() => vi.fn())
vi.mock('svelte-sonner', () => ({ toast }))

beforeEach(() => toast.mockClear())

const page = { id: 'p1', title: 'Deploying to production' }
const file = 'https://turtle.example/p/p1/deploying-to-production.md'

test('a Page’s Markdown is at its own address with .md appended', () => {
  expect(markdownAddress(page, 'https://turtle.example')).toBe(file)
})

test('where an assistant can read the Markdown without an account, the menu offers opening it in ChatGPT and Claude', () => {
  expect(copyPageItems(true)).toEqual(['copy-markdown', 'copy-address', 'view-markdown', 'open-chatgpt', 'open-claude'])
  expect(copyPageItems(false)).toEqual(['copy-markdown', 'copy-address', 'view-markdown'])
})

test('an assistant starts a chat asked to read the Markdown address', () => {
  const prompt = encodeURIComponent(`Read ${file} so I can ask questions about it.`)
  expect(assistantAddress('chatgpt', file)).toBe(`https://chatgpt.com/?q=${prompt}`)
  expect(assistantAddress('claude', file)).toBe(`https://claude.ai/new?q=${prompt}`)
})

test('copying as Markdown puts the Page’s Markdown file on the clipboard and says so', async () => {
  const writeText = vi.fn(async () => {})
  const fetched = vi.fn(async () => new Response('# Deploying to production\n'))
  await copyMarkdown(page, 'https://turtle.example', { writeText }, fetched)
  expect(fetched).toHaveBeenCalledWith(file)
  expect(writeText).toHaveBeenCalledWith('# Deploying to production\n')
  expect(toast).toHaveBeenCalledWith('Markdown copied', { description: 'Deploying to production' })
})

test('when the Markdown cannot be read, nothing is copied and the person is told', async () => {
  const writeText = vi.fn(async () => {})
  await copyMarkdown(page, 'https://turtle.example', { writeText }, async () => new Response('', { status: 404 }))
  expect(writeText).not.toHaveBeenCalled()
  expect(toast).toHaveBeenCalledWith('The Markdown could not be copied. Try again.')
})

test('copying the Markdown address puts it on the clipboard, or shows it when the clipboard refuses', async () => {
  const writeText = vi.fn(async () => {})
  await copyMarkdownAddress(page, 'https://turtle.example', { writeText })
  expect(writeText).toHaveBeenCalledWith(file)
  expect(toast).toHaveBeenCalledWith('Markdown address copied', { description: 'Deploying to production' })

  await copyMarkdownAddress(page, 'https://turtle.example', undefined)
  expect(toast).toHaveBeenLastCalledWith('The address could not be copied. Copy it from here.', { description: file })
})

test('where the clipboard takes content still on its way, the Markdown is handed to it at once, as Safari needs', async () => {
  class Item {
    constructor(readonly items: Record<string, Promise<Blob>>) {}
  }
  vi.stubGlobal('ClipboardItem', Item)
  const written: Item[] = []
  const write = vi.fn(async (items: Item[]) => void written.push(...items))
  const writeText = vi.fn(async () => {})
  await copyMarkdown(page, 'https://turtle.example', { write, writeText } as unknown as Clipboard, async () => new Response('# Deploying\n'))
  vi.unstubAllGlobals()
  expect(writeText).not.toHaveBeenCalled()
  expect(await (await written[0].items['text/plain']).text()).toBe('# Deploying\n')
  expect(toast).toHaveBeenCalledWith('Markdown copied', { description: 'Deploying to production' })
})
