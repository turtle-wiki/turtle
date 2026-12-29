import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { checkConfluenceExport, confluenceAddressProblem, importConfluenceFromFile, importFromFile, stageOf } from './importing'
import type { Coverage, ImportProgress } from './operations.gen'
import { OperationError } from './ops'

const call = vi.hoisted(() => vi.fn())
const upload = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call, upload }))
const toast = vi.hoisted(() =>
  Object.assign(vi.fn(), { error: vi.fn(), success: vi.fn(), warning: vi.fn(), loading: vi.fn((_title: string, _options?: { id?: string; description: string }) => 'import-toast') }),
)
vi.mock('svelte-sonner', () => ({ toast }))
const session = vi.hoisted(() => ({ limits: { attachment_bytes: 25 * 1024 * 1024, import_bytes: 2048 * 1024 * 1024 } }))
vi.mock('./session.svelte', () => ({ session }))
const router = vi.hoisted(() => ({ navigate: vi.fn() }))
vi.mock('./router.svelte', () => ({ router }))

beforeEach(() => {
  vi.clearAllMocks()
  vi.useFakeTimers()
  session.limits.import_bytes = 2048 * 1024 * 1024
  upload.mockResolvedValue({ upload_id: 'u1', bytes: 4 })
})
afterEach(() => vi.useRealTimers())

const zip = new File([new Uint8Array([0x50, 0x4b, 0x03, 0x04])], 'KB.zip', { type: 'application/zip' })
const MB = 1024 * 1024

function coverage(extra: Partial<Coverage> = {}): Coverage {
  return {
    space: 'Knowledge Base',
    pages: 86,
    folders: 22,
    attachments: 212,
    exact_pages: 53,
    exact_percent: 97,
    kept_percent: 99,
    elements: [
      { name: 'toc macro', outcome: 'placeholder', becomes: 'A placeholder.', count: 1, pages: ['Runbook'] },
      { name: 'missing attachment', outcome: 'left_out', becomes: 'Nothing.', count: 2, pages: ['Guide'] },
      { name: 'panel macro', outcome: 'approximate', becomes: 'A Callout.', count: 14, pages: ['Setup'] },
      { name: 'paragraph', outcome: 'exact', becomes: 'A paragraph.', count: 3323, pages: ['Home'] },
    ],
    not_imported: [
      { what: 'Comments', count: 5 },
      { what: 'Earlier versions of pages', count: 294 },
    ],
    too_large: [],
    attachment_limit_bytes: 25 * MB,
    ...extra,
  }
}

function progress(extra: Partial<ImportProgress>): ImportProgress {
  return { import_id: 'i1', stage: 'reading', done: 0, total: 0, ...extra }
}

/** Runs an import to its end, letting the time pass that it waits between asking. */
async function ended<T>(importing: Promise<T>): Promise<T> {
  await vi.runAllTimersAsync()
  return importing
}

test('a Confluence export is uploaded, its import started where asked and followed until it is done, and the toast leads to the report Page', async () => {
  const imported = { import_id: 'i1', entries: [], problems: [], report_page_id: 'r1' }
  call
    .mockResolvedValueOnce(progress({}))
    .mockResolvedValueOnce(progress({ stage: 'creating', done: 40, total: 108, coverage: coverage() }))
    .mockResolvedValueOnce(progress({ stage: 'done', done: 86, total: 86, coverage: coverage(), imported }))

  const done = await ended(importConfluenceFromFile({ area_id: 'a1', parent_id: 'f1' }, zip, 'Archive'))

  expect(done).toBe(true)
  expect(upload).toHaveBeenCalledWith(zip, expect.any(Function), undefined)
  expect(call).toHaveBeenCalledWith('start_import_confluence', { area_id: 'a1', parent_id: 'f1', upload_id: 'u1' })
  expect(call).toHaveBeenCalledWith('get_import_progress', { import_id: 'i1' })
  const [title, options] = toast.success.mock.calls[0] as [string, { id: string; description: string; duration: number; action: { label: string; onClick: () => void } }]
  expect(title).toBe('Imported Knowledge Base into Archive')
  expect(options.description).toBe(
    '97 % of the content came across exactly, 99 % at least approximately. 33 of the 86 Pages are to check.\nThe report beside the import lists them.',
  )
  expect(options.action.label).toBe('Open report')
  options.action.onClick()
  expect(router.navigate).toHaveBeenCalledWith('/p/r1/import-report')
})

test('the address of the Confluence goes with the import when the person gave one, and not otherwise', async () => {
  const imported = { import_id: 'i1', entries: [], problems: [], report_page_id: 'r1' }
  call.mockResolvedValue(progress({ stage: 'done', coverage: coverage(), imported }))

  await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki', ' https://example.atlassian.net/wiki '))
  await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki', '  '))

  expect(call).toHaveBeenNthCalledWith(1, 'start_import_confluence', { area_id: 'a1', upload_id: 'u1', confluence_url: 'https://example.atlassian.net/wiki' })
  expect(call).toHaveBeenNthCalledWith(2, 'start_import_confluence', { area_id: 'a1', upload_id: 'u1' })
})

test('an address of a Confluence is a web address or left empty', () => {
  const problem = 'Enter the address of your Confluence as its web address, such as https://example.atlassian.net/wiki, or leave it empty.'
  for (const fine of ['', '  ', 'https://example.atlassian.net/wiki', 'http://confluence.example.com/', ' HTTPS://wiki.example.org:8443/confluence ']) {
    expect(confluenceAddressProblem(fine), fine).toBeNull()
  }
  for (const wrong of ['example.atlassian.net/wiki', 'ftp://example.org', 'https://', 'https://exa mple.org', 'https://example.org/wiki?x=1', 'javascript:alert(1)']) {
    expect(confluenceAddressProblem(wrong), wrong).toBe(problem)
  }
})

test('the toast tells how much of the ZIP is uploaded and then how far the import has got', async () => {
  upload.mockImplementation(async (_file, uploaded: (share: number) => void) => {
    uploaded(0.456)
    return { upload_id: 'u1', bytes: 4 }
  })
  call
    .mockResolvedValueOnce(progress({}))
    .mockResolvedValueOnce(progress({ stage: 'creating', done: 40, total: 108 }))
    .mockResolvedValueOnce(progress({ stage: 'writing', done: 12, total: 86 }))
    .mockResolvedValueOnce(progress({ stage: 'done', imported: { import_id: 'i1', entries: [], problems: [] } }))

  await ended(importFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  const told = toast.loading.mock.calls.map(([, options]) => options?.description)
  expect(told).toEqual([
    'Uploading: 0 % of 4 bytes',
    'Uploading: 45 % of 4 bytes',
    'Reading the ZIP…',
    'Reading the ZIP…',
    'Creating Pages and Folders: 40 of 108',
    "Writing the Pages' content: 12 of 86",
  ])
  expect(toast.success).toHaveBeenCalledWith('Imported KB.zip', { id: 'import-toast', description: 'Into Wiki' })
})

test('attachments too large for this Turtle are told as soon as the space is read, and once in the report', async () => {
  const tooLarge = coverage({ too_large: [{ file: 'Deploy/video.mp4', bytes: 31.5 * MB }] })
  const problems = [
    { file: 'Deploy/video.mp4', message: 'It is 31.5 MB, larger than 25 MB, …' },
    { file: 'Deploy/gone.pdf', message: 'Its file is not in the export, so it was left out.' },
  ]
  call.mockResolvedValueOnce(progress({})).mockResolvedValueOnce(progress({ stage: 'done', coverage: tooLarge, imported: { import_id: 'i1', entries: [], problems } }))
  const toldLine =
    'Left out as larger than 25 MB, the most this Turtle accepts for one file: Deploy/video.mp4 (31.5 MB). Whoever runs Turtle can raise that limit with TURTLE_MAX_ATTACHMENT_MB.'

  await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(stageOf(progress({ stage: 'creating', done: 1, total: 9, coverage: tooLarge }))).toBe(`Creating Pages and Folders: 1 of 9\n${toldLine}`)
  const [, { description }] = toast.success.mock.calls[0] as [string, { description: string }]
  expect(description.split('\n')[1]).toBe('2 files did not come across. The report beside the import lists them and the Pages to check.')
})

test('a ZIP larger than this Turtle imports is refused before it is sent', async () => {
  session.limits.import_bytes = 3

  const imported = await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(imported).toBe(false)
  expect(upload).not.toHaveBeenCalled()
  expect(toast.error).toHaveBeenCalledWith(
    'KB.zip is 4 bytes, larger than 3 bytes, the most this Turtle imports at once. Import it in parts, or ask whoever runs Turtle to raise the limit with TURTLE_MAX_IMPORT_MB.',
  )
})

test('a second ZIP is not sent while one is still uploading, and may be once that is done', async () => {
  let arrived: (uploaded: { upload_id: string; bytes: number }) => void = () => {}
  upload.mockImplementationOnce(() => new Promise(resolve => (arrived = resolve)))
  call.mockResolvedValue(progress({ stage: 'done', imported: { import_id: 'i1', entries: [], problems: [] } }))
  const first = importFromFile({ area_id: 'a1' }, zip, 'Wiki')
  await vi.advanceTimersByTimeAsync(0)

  const second = await ended(importFromFile({ area_id: 'a1' }, new File([], 'Other.zip'), 'Wiki'))

  expect(second).toBe(false)
  expect(upload).toHaveBeenCalledTimes(1)
  expect(toast.error).toHaveBeenCalledWith('KB.zip is still uploading. Wait until it is done, then import Other.zip.')
  arrived({ upload_id: 'u1', bytes: 4 })
  expect(await ended(first)).toBe(true)
  expect(await ended(importFromFile({ area_id: 'a1' }, zip, 'Wiki'))).toBe(true)
  call.mockReset()
})

test('when the ZIP cannot be uploaded, no import is started and the toast says why', async () => {
  upload.mockRejectedValueOnce(new OperationError('invalid_input', 'This ZIP is larger than 2 GB, the most this Turtle imports at once.'))

  const imported = await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(imported).toBe(false)
  expect(call).not.toHaveBeenCalled()
  expect(toast.error).toHaveBeenCalledWith('This ZIP is larger than 2 GB, the most this Turtle imports at once.', { id: 'import-toast' })
})

test('when the import cannot start, nothing is reported as imported and the toast says why', async () => {
  call.mockRejectedValueOnce(new OperationError('not_permitted', 'You need the Write Role to import here.'))

  const imported = await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(imported).toBe(false)
  expect(toast.error).toHaveBeenCalledWith('You need the Write Role to import here.', { id: 'import-toast' })
})

test('when the import fails while running, nothing is reported as imported and the toast says why', async () => {
  call.mockResolvedValueOnce(progress({})).mockResolvedValueOnce(progress({ stage: 'failed', error: "The export's entities.xml could not be read." }))

  const imported = await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(imported).toBe(false)
  expect(toast.error).toHaveBeenCalledWith("The export's entities.xml could not be read.", { id: 'import-toast' })
})

test('an import that fails once it has created Pages says that they are kept and how to undo them', async () => {
  call
    .mockResolvedValueOnce(progress({}))
    .mockResolvedValueOnce(progress({ stage: 'creating', done: 3, total: 9 }))
    .mockResolvedValueOnce(progress({ stage: 'failed', error: 'Something went wrong.' }))

  await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(toast.error).toHaveBeenCalledWith(
    'Something went wrong. What it created before is kept; to undo it, choose Imports in the menu of the Area.',
    { id: 'import-toast' },
  )
})

test('what did not come across from Markdown is named file by file', async () => {
  const problems = [{ file: 'Runbook/_attachments/big.bin', message: 'It is 30 MB, larger than 25 MB, …' }]
  call.mockResolvedValueOnce(progress({})).mockResolvedValueOnce(progress({ stage: 'done', imported: { import_id: 'i1', entries: [], problems } }))

  await ended(importFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  expect(toast.warning).toHaveBeenCalledWith('Imported KB.zip, but one file did not come across', {
    id: 'import-toast',
    description: 'Runbook/_attachments/big.bin: It is 30 MB, larger than 25 MB, …',
    duration: 30_000,
  })
})

test('when an import from Markdown leaves a report, the toast leads to it instead of listing what did not come across', async () => {
  const problems = [{ file: 'notes.pdf', message: 'It is not Markdown, …' }]
  const imported = { import_id: 'i1', entries: [], problems, report_page_id: 'r1' }
  call.mockResolvedValueOnce(progress({})).mockResolvedValueOnce(progress({ stage: 'done', imported }))

  await ended(importFromFile({ area_id: 'a1' }, zip, 'Wiki'))

  const [title, options] = toast.warning.mock.calls[0] as [string, { id: string; description: string; action: { label: string; onClick: () => void } }]
  expect(title).toBe('Imported KB.zip, but not all of it came across')
  expect(options.description).toBe('The report beside the import lists what did not and the Pages to check.')
  expect(options.action.label).toBe('Open report')
  options.action.onClick()
  expect(router.navigate).toHaveBeenCalledWith('/p/r1/import-report')
})

test('while an import from Confluence links earlier imports to itself, the toast tells how many of their Pages it has looked through', () => {
  expect(stageOf(progress({ stage: 'linking', done: 3, total: 40 }))).toBe('Linking Pages imported earlier: 3 of 40')
})

test('a check uploads the ZIP, tells how far it is and answers with what would come across, without starting an import or a toast', async () => {
  upload.mockImplementation(async (_file, uploaded: (share: number) => void) => {
    uploaded(0.456)
    return { upload_id: 'u1', bytes: 4 }
  })
  call.mockResolvedValueOnce(coverage())
  const told: string[] = []

  const checked = await checkConfluenceExport({ file: zip, confluenceUrl: ' https://example.atlassian.net/wiki ' }, stage => told.push(stage), new AbortController().signal)

  expect(checked).toEqual({ coverage: coverage(), uploadId: 'u1' })
  expect(call.mock.calls).toEqual([['check_confluence_import', { upload_id: 'u1', confluence_url: 'https://example.atlassian.net/wiki' }]])
  expect(told).toEqual(['Uploading: 0 % of 4 bytes', 'Uploading: 45 % of 4 bytes', 'Reading the space and looking at each page…'])
  expect(toast.loading).not.toHaveBeenCalled()
})

test('a check that fails says why, as a sentence', async () => {
  const check = (file = zip) => checkConfluenceExport({ file, confluenceUrl: '' }, () => {}, new AbortController().signal)

  call.mockRejectedValueOnce(new OperationError('invalid_input', 'This ZIP is not a Confluence space export.'))
  await expect(check()).rejects.toThrow('This ZIP is not a Confluence space export.')
  session.limits.import_bytes = 3
  await expect(check()).rejects.toThrow('KB.zip is 4 bytes, larger than 3 bytes, the most this Turtle imports at once.')
  expect(upload).toHaveBeenCalledTimes(1)
})

test('a check stopped while its ZIP is uploading stops the upload, reads nothing and leaves room for the next ZIP', async () => {
  upload.mockImplementationOnce((_file, _uploaded, signal: AbortSignal) => new Promise((_, reject) => signal.addEventListener('abort', () => reject(signal.reason))))
  const stop = new AbortController()
  const check = checkConfluenceExport({ file: zip, confluenceUrl: '' }, () => {}, stop.signal)

  stop.abort()

  await expect(check).rejects.toBe(stop.signal.reason)
  expect(call).not.toHaveBeenCalled()
  call.mockResolvedValueOnce(coverage())
  await expect(checkConfluenceExport({ file: zip, confluenceUrl: '' }, () => {}, new AbortController().signal)).resolves.toMatchObject({ uploadId: 'u1' })
})

test('a ZIP that was checked is imported from its upload, without being uploaded again', async () => {
  const imported = { import_id: 'i1', entries: [], problems: [], report_page_id: 'r1' }
  call.mockResolvedValueOnce(progress({ stage: 'done', coverage: coverage(), imported }))

  expect(await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki', '', 'checked'))).toBe(true)

  expect(upload).not.toHaveBeenCalled()
  expect(call).toHaveBeenCalledWith('start_import_confluence', { area_id: 'a1', upload_id: 'checked' })
  expect(toast.loading.mock.calls.map(([, options]) => options?.description)).toEqual(['Reading the ZIP…'])
})

test('a ZIP that was checked is uploaded again when its upload is gone, as after an hour', async () => {
  const imported = { import_id: 'i1', entries: [], problems: [], report_page_id: 'r1' }
  call.mockRejectedValueOnce(new OperationError('not_found', 'There is no such upload.')).mockResolvedValueOnce(progress({ stage: 'done', coverage: coverage(), imported }))

  expect(await ended(importConfluenceFromFile({ area_id: 'a1' }, zip, 'Wiki', '', 'checked'))).toBe(true)

  expect(upload).toHaveBeenCalledTimes(1)
  expect(call).toHaveBeenLastCalledWith('start_import_confluence', { area_id: 'a1', upload_id: 'u1' })
  expect(toast.error).not.toHaveBeenCalled()
})
