import { flushSync } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import type { Area, Entry, Member } from './operations.gen'

// The palette reads where the person is from the address, which a test has no browser for.
vi.hoisted(() => {
  vi.stubGlobal('location', { pathname: '/p/p1/runbook', search: '', hash: '', origin: 'https://turtle.example' })
  vi.stubGlobal('window', { addEventListener() {} })
})
const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
vi.mock('svelte-sonner', () => ({ toast: Object.assign(vi.fn(), { error: vi.fn() }) }))
const exportPdfToFile = vi.hoisted(() => vi.fn())
vi.mock('./exporting', async original => ({ ...(await original<typeof import('./exporting')>()), exportPdfToFile, exportToFile: vi.fn() }))

import { navigation } from './navigation.svelte'
import { OperationError } from './ops'
import { commandPalette } from './palette.svelte'
import { session } from './session.svelte'
import { toast } from 'svelte-sonner'

const page = { id: 'p1', kind: 'page', title: 'Runbook', role: 'read', own_grants: false, children: [] } as Entry
const area = { id: 'a1', name: 'Engineering', role: 'read', personal: false } as Area
const style = (id: string, name: string, is_default = false) => ({ id, name, is_default })

/** What the operations answer; a test sets the PDF Styles there are and the tree. */
let pdfStyles: ReturnType<typeof style>[] = []
let entries: Entry[] = [page]

/** A search field with its palette, and the keys a person presses in it. */
function field() {
  let value = $state('')
  const finished = vi.fn()
  const palette = commandPalette({ get value() { return value }, set: to => (value = to) }, finished)
  const press = async (key: string) => {
    palette.keydown({ key, preventDefault() {} } as KeyboardEvent)
    // What a key starts is done once the operations it calls have answered.
    await vi.waitFor(() => expect(palette.busy).toBe(false))
    flushSync()
  }
  return {
    palette,
    finished,
    press,
    get value() {
      return value
    },
    type(text: string) {
      value = text
      palette.typed()
      flushSync()
    },
    /** Types what finds one command or choice, and takes it. */
    async take(text: string) {
      this.type(text)
      await press('Enter')
    },
    options: () => palette.groups.flatMap(group => group.options.map(option => option.name)),
  }
}

let searching: ReturnType<typeof field>

beforeEach(async () => {
  vi.clearAllMocks()
  call.mockImplementation(async (operation: string) => {
    if (operation === 'list_areas') return { areas: [area] }
    if (operation === 'get_tree') return { entries }
    if (operation === 'list_pdf_styles') return { pdf_styles: pdfStyles }
    return {}
  })
  exportPdfToFile.mockResolvedValue(undefined)
  session.signedIn({ guest: false, workspace_admin: false } as Member)
  await navigation.refreshAreas()
  await navigation.loadTree(area.id)
  pdfStyles = [style('s1', 'Plain', true), style('s2', 'Letterhead')]
  searching = field()
})

/** Shows the Page with an entry beneath it, as the tree the person sees has it. */
async function withSubpage(kind: 'page' | 'folder') {
  const beneath = { id: 'c1', kind, title: 'Deploy', role: 'read', own_grants: false, children: [] } as Entry
  entries = [{ ...page, children: [beneath] }]
  await navigation.loadTree(area.id)
  entries = [page]
}

test('exporting a Page with subpages as PDF asks first whether they come along, with them first', async () => {
  await withSubpage('page')
  await searching.take('>export as pdf')
  expect(searching.palette.step?.label).toBe('Export Runbook as PDF')
  expect(searching.options()).toEqual(['With subpages', 'Only this page'])

  await searching.take('only')
  expect(searching.palette.step?.label).toBe('PDF Style')
  await searching.take('plain')
  await searching.take('Draft')

  expect(exportPdfToFile).toHaveBeenCalledWith({ area_id: 'a1', entry_id: 'p1', include_subpages: false, pdf_style_id: 's1', subtitle: 'Draft' })
})

test('Enter on the first choice exports a Page with what is beneath it', async () => {
  await withSubpage('folder')
  await searching.take('>export as pdf')
  await searching.press('Enter')
  await searching.take('plain')
  await searching.press('Enter')

  expect(exportPdfToFile).toHaveBeenCalledWith({ area_id: 'a1', entry_id: 'p1', include_subpages: true, pdf_style_id: 's1' })
})

test('Escape steps back from the PDF Styles to the choice of subpages', async () => {
  await withSubpage('page')
  await searching.take('>pdf')
  await searching.take('only')

  await searching.press('Escape')
  expect(searching.options()).toEqual(['Only this page'])
  expect(exportPdfToFile).not.toHaveBeenCalled()
})

test('exporting as PDF asks for the PDF Style, then for the subtitle, and exports with both', async () => {
  await searching.take('>export as pdf')
  expect(searching.palette.step?.label).toBe('PDF Style')
  expect(searching.options()).toEqual(['Plain (default)', 'Letterhead'])

  await searching.take('letter')
  expect(searching.palette.step).toMatchObject({ kind: 'text', label: 'Subtitle on the cover (optional)' })
  expect(searching.value).toBe('')
  expect(exportPdfToFile).not.toHaveBeenCalled()

  await searching.take('  Third quarter ')
  expect(exportPdfToFile).toHaveBeenCalledWith({ area_id: 'a1', entry_id: 'p1', pdf_style_id: 's2', subtitle: 'Third quarter' })
  expect(searching.palette.active).toBe(false)
  expect(searching.finished).toHaveBeenCalledOnce()
})

test('Enter on an empty field exports without a subtitle', async () => {
  await searching.take('>export as pdf')
  await searching.take('plain')
  await searching.press('Enter')

  expect(exportPdfToFile).toHaveBeenCalledWith({ area_id: 'a1', entry_id: 'p1', pdf_style_id: 's1' })
  expect(searching.palette.active).toBe(false)
})

test('with one PDF Style, the subtitle is all that is asked for', async () => {
  pdfStyles = [style('s1', 'Plain', true)]
  await searching.take('>export as pdf')
  expect(searching.palette.step).toMatchObject({ kind: 'text', label: 'Subtitle on the cover (optional)' })

  await searching.take('Draft')
  expect(exportPdfToFile).toHaveBeenCalledWith({ area_id: 'a1', entry_id: 'p1', subtitle: 'Draft' })
})

test('Escape steps back from the subtitle to the PDF Styles, and from there to the commands', async () => {
  await searching.take('>pdf')
  await searching.take('letter')
  searching.type('Third quarter')

  await searching.press('Escape')
  expect(searching.palette.step?.label).toBe('PDF Style')
  expect(searching.value).toBe('letter')
  expect(searching.options()).toEqual(['Letterhead'])

  await searching.press('Escape')
  expect(searching.palette.step).toBeNull()
  expect(searching.value).toBe('>pdf')
  expect(exportPdfToFile).not.toHaveBeenCalled()
  expect(searching.finished).not.toHaveBeenCalled()
})

test('with one PDF Style, Escape steps back from the subtitle to the commands', async () => {
  pdfStyles = [style('s1', 'Plain', true)]
  await searching.take('>pdf')
  await searching.press('Escape')

  expect(searching.palette.step).toBeNull()
  expect(searching.value).toBe('>pdf')
})

test('a PDF Export that is refused says why and keeps the subtitle, to try again', async () => {
  exportPdfToFile.mockRejectedValueOnce(new OperationError('invalid_input', 'The subtitle is too long.'))
  await searching.take('>pdf')
  await searching.take('plain')
  await searching.take('Third quarter')

  expect(searching.palette.error).toBe('The subtitle is too long.')
  expect(searching.palette.step?.kind).toBe('text')
  expect(searching.value).toBe('Third quarter')
  expect(searching.finished).not.toHaveBeenCalled()
})

test('stepping back from a PDF Export that was refused takes the refusal away', async () => {
  exportPdfToFile.mockRejectedValueOnce(new OperationError('invalid_input', 'The subtitle is too long.'))
  await searching.take('>pdf')
  await searching.take('plain')
  await searching.take('Third quarter')

  await searching.press('Escape')
  expect(searching.palette.error).toBeNull()
  expect(searching.palette.step?.label).toBe('PDF Style')
})

test('Escape while a PDF Export is being made does not step back from it', async () => {
  let finish = () => {}
  exportPdfToFile.mockReturnValueOnce(new Promise<void>(resolve => (finish = resolve)))
  await searching.take('>pdf')
  await searching.take('letter')
  searching.type('Third quarter')
  searching.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  expect(searching.palette.busy).toBe(true)

  expect(searching.palette.keydown({ key: 'Escape', preventDefault() {} } as KeyboardEvent)).toBe(true)
  expect(searching.palette.step?.kind).toBe('text')
  expect(searching.value).toBe('Third quarter')

  finish()
  await vi.waitFor(() => expect(searching.palette.busy).toBe(false))
  expect(searching.palette.active).toBe(false)
  expect(searching.finished).toHaveBeenCalledOnce()
})

test('a PDF Export left while it is being made leaves the field alone, and a refusal is a toast', async () => {
  let refuse = (_: unknown) => {}
  exportPdfToFile.mockReturnValueOnce(new Promise<void>((_, reject) => (refuse = reject)))
  await searching.take('>pdf')
  await searching.take('plain')
  searching.type('Third quarter')
  searching.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)

  searching.palette.cancel()
  searching.type('runbook')
  refuse(new OperationError('invalid_input', 'The subtitle is too long.'))
  await vi.waitFor(() => expect(searching.palette.busy).toBe(false))

  expect(searching.value).toBe('runbook')
  expect(searching.palette.error).toBeNull()
  expect(searching.finished).not.toHaveBeenCalled()
  expect(toast.error).toHaveBeenCalledWith('The subtitle is too long.')
})

test('a PDF Export left while it is being made does not empty the field once it is made', async () => {
  let finish = () => {}
  exportPdfToFile.mockReturnValueOnce(new Promise<void>(resolve => (finish = resolve)))
  await searching.take('>pdf')
  await searching.take('plain')
  searching.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)

  searching.palette.cancel()
  searching.type('runbook')
  finish()
  await vi.waitFor(() => expect(searching.palette.busy).toBe(false))

  expect(searching.value).toBe('runbook')
  expect(searching.finished).not.toHaveBeenCalled()
})
