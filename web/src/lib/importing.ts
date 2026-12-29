/*
 * Importing a ZIP of Markdown files, such as an Export, or a Confluence
 * space exported as CSV or XML, into an Area or beneath an Entry. A ZIP larger
 * than this Turtle imports is refused before it is sent. Otherwise it is
 * uploaded as the file it is, and the import of it started, which then runs
 * on the server while a toast tells how far the upload and then the import
 * have got; at the end,
 * the toast tells what did not come across, and leads to the report Page
 * when the import left one. A Confluence space can be checked first: its ZIP
 * is uploaded the same way and only looked at, and an import then takes the
 * same upload.
 */
import { toast } from 'svelte-sonner'
import { fileSize } from './attachments'
import { t } from './i18n.svelte'
import type { Coverage, ImportProgress, Imported } from './operations.gen'
import { call, OperationError, upload, type Input } from './ops'
import { router } from './router.svelte'
import { reportLabel } from './imports'
import { pageAddress } from './routes'
import { session } from './session.svelte'

/** How long to wait between asking how far an import has got, in milliseconds. */
export const ASKED_EVERY = 1000

/** Where an import goes: the Area, and the Page or Folder to import beneath, if any. */
type Where = Pick<Input<'start_import'>, 'area_id' | 'parent_id'>

/** Lets the person choose a ZIP; null if they close the picker without one. */
export function chooseZip(): Promise<File | null> {
  return new Promise(resolve => {
    const picker = document.createElement('input')
    picker.type = 'file'
    picker.accept = '.zip,application/zip'
    picker.addEventListener('change', () => resolve(picker.files?.[0] ?? null))
    picker.addEventListener('cancel', () => resolve(null))
    picker.click()
  })
}

/**
 * Imports a ZIP where `input` says, `into` naming that place for the toast.
 * Returns whether anything was imported, so the tree is loaded again.
 */
export async function importFromFile(input: Where, file: File, into: string): Promise<boolean> {
  const ended = await run(file, upload_id => call('start_import', { ...input, upload_id }))
  if (!ended) return false
  const { problems, report_page_id: report } = ended.imported
  if (report) {
    toast.warning(t('importing.partly_title', { file: file.name }), {
      id: ended.toast,
      description: t('importing.partly_description'),
      duration: 15_000,
      action: openReport(report),
    })
  } else if (problems.length === 0) {
    toast.success(t('importing.imported', { file: file.name }), { id: ended.toast, description: t('importing.into', { place: into }) })
  } else {
    toast.warning(t('importing.files_missing_title', { file: file.name, count: problems.length }), {
      id: ended.toast,
      description: problems.map(problem => `${problem.file}: ${problem.message}`).join('\n'),
      // Long enough to read the list, which says what to look into.
      duration: 30_000,
    })
  }
  return true
}

/**
 * What an import from Confluence reads: the ZIP of the exported space, and the address of its Confluence, empty if the
 * person gave none. `uploadId` is the upload of the ZIP that a check left, if it was checked first.
 */
export type ConfluenceSource = { file: File; confluenceUrl: string; uploadId?: string }

/** What a check of a Confluence export found, and the upload it left, to import. */
export type Checked = { coverage: Coverage; uploadId: string }

/** The address of a Confluence as an operation takes it; nothing if the person gave none. */
function addressInput(confluenceUrl: string): { confluence_url?: string } {
  const address = confluenceUrl.trim()
  return address ? { confluence_url: address } : {}
}

/**
 * Uploads a Confluence export and tells how much of it would come across,
 * without importing anything. `told` is given how far it has got, as a
 * sentence, and `stop` ends the upload. Fails with an OperationError saying
 * why, or with the reason `stop` was given.
 */
export async function checkConfluenceExport({ file, confluenceUrl }: ConfluenceSource, told: (stage: string) => void, stop: AbortSignal): Promise<Checked> {
  const refused = whyNotSent(file, 'importing.still_uploading_check')
  if (refused) throw new OperationError('invalid_input', refused)
  told(sent(file, 0))
  const uploadId = await send(file, told, stop)
  stop.throwIfAborted()
  told(t('importing.checking'))
  return { coverage: await call('check_confluence_import', { upload_id: uploadId, ...addressInput(confluenceUrl) }), uploadId }
}

/** What is wrong with an address given for a Confluence, as a sentence; null if nothing is, or none was given. */
export function confluenceAddressProblem(address: string): string | null {
  const given = address.trim()
  if (!given || /^https?:\/\/[^\s/?#<>"]+[^\s?#<>"]*$/i.test(given)) return null
  return t('importing.address_problem')
}

/**
 * Imports a Confluence space exported as CSV or XML where `input` says, `into`
 * naming that place. With `confluenceUrl`, the address of the Confluence it
 * was exported from, links to pages that are not imported lead there. The
 * report on it is a Page beside the import; the toast tells how much came
 * across and leads there. `uploadId` is the upload a check of the file left.
 * Returns whether anything was imported, so the tree is loaded again.
 */
export async function importConfluenceFromFile(input: Where, file: File, into: string, confluenceUrl = '', uploadId?: string): Promise<boolean> {
  const ended = await run(file, upload_id => call('start_import_confluence', { ...input, upload_id, ...addressInput(confluenceUrl) }), uploadId)
  if (!ended?.coverage) return false
  const { coverage, imported } = ended
  const toCheck = coverage.pages - coverage.exact_pages
  const lines = [t('importing.coverage', { exact: coverage.exact_percent, kept: coverage.kept_percent, toCheck, pages: coverage.pages })]
  const files = imported.problems.length
  lines.push(
    files === 0
      ? t(toCheck === 0 ? 'importing.report_tells_more' : 'importing.report_lists_pages')
      : t('importing.files_missing_report', { files, toCheck }),
  )
  const report = imported.report_page_id
  toast.success(t('importing.confluence_imported', { space: coverage.space, place: into }), {
    id: ended.toast,
    description: lines.join('\n'),
    duration: 15_000,
    action: report ? openReport(report) : undefined,
  })
  return true
}

/** The toast's action that leads to an import's report Page. */
function openReport(reportPageId: string) {
  return { label: t('importing.open_report'), onClick: () => router.navigate(pageAddress(reportPageId, reportLabel())) }
}

/** The attachments a space holds that are larger than this Turtle accepts, in one line; empty if there are none. */
function tooLargeLine(coverage: Coverage): string {
  if (coverage.too_large.length === 0) return ''
  const files = coverage.too_large.map(file => `${file.file} (${fileSize(file.bytes)})`).join(', ')
  return t('importing.too_large', { limit: fileSize(coverage.attachment_limit_bytes), files })
}

/** The name of the ZIP being uploaded right now, if one is. */
let uploading: string | null = null

/**
 * Why a ZIP cannot be sent now, as a sentence; null if it can. Turtle takes
 * one ZIP of a person at a time, and refusing a second one while it is being
 * sent would show as a broken connection. `busy` is what to say then.
 */
function whyNotSent(file: File, busy: 'importing.still_uploading' | 'importing.still_uploading_check'): string | null {
  if (uploading) return t(busy, { uploading, file: file.name })
  const limit = session.limits?.import_bytes
  if (limit !== undefined && file.size > limit) {
    return t('importing.zip_too_large', { file: file.name, size: fileSize(file.size), limit: fileSize(limit) })
  }
  return null
}

/** How much of a ZIP is sent, `share` from 0 to 1, as a person reads it. */
function sent(file: File, share: number): string {
  return t('importing.uploading', { percent: Math.floor(share * 100), size: fileSize(file.size) })
}

/** Uploads a ZIP, giving `told` how much of it is sent, and returns the ID of the upload. */
async function send(file: File, told: (stage: string) => void, stop?: AbortSignal): Promise<string> {
  uploading = file.name
  try {
    return (await upload(file, share => told(sent(file, share)), stop)).upload_id
  } finally {
    uploading = null
  }
}

/** An import that is done, with the toast that followed it, to tell the outcome in. */
type Ended = { toast: string | number; imported: Imported; coverage: Coverage | null }

/**
 * Uploads `file`, telling what share of it is sent, starts the import of
 * the upload with `start`, and follows it until it ends, telling how far it
 * has got in a toast. A ZIP larger than this Turtle imports is not sent. A
 * failure is told in the toast, and then there is nothing. With `uploadId`,
 * an upload a check left, the ZIP is sent only if that upload is gone.
 */
async function run(file: File, start: (upload_id: string) => Promise<ImportProgress>, uploadId?: string): Promise<Ended | null> {
  const refused = uploadId ? null : whyNotSent(file, 'importing.still_uploading')
  if (refused) {
    toast.error(refused)
    return null
  }
  const title = t('importing.importing', { file: file.name })
  const id = toast.loading(title, { description: uploadId ? t('importing.reading') : sent(file, 0) })
  const tell = (description: string) => toast.loading(title, { id, description })
  let progress: ImportProgress
  try {
    progress = (uploadId && (await startLeft(uploadId, start))) || (await sendAndStart(file, start, tell))
  } catch (caught) {
    toast.error(caught instanceof OperationError ? caught.message : t('importing.not_imported', { file: file.name }), { id })
    return null
  }
  /** Whether it got as far as creating Pages and Folders, which a failure keeps. */
  let creating = false
  while (progress.stage !== 'done' && progress.stage !== 'failed') {
    creating ||= progress.stage === 'creating' || progress.stage === 'writing' || progress.stage === 'linking'
    tell(stageOf(progress))
    await new Promise(resolve => setTimeout(resolve, ASKED_EVERY))
    try {
      progress = await call('get_import_progress', { import_id: progress.import_id })
    } catch {
      // The import goes on without anyone asking.
      toast.error(t('importing.progress_lost', { file: file.name }), { id })
      return null
    }
  }
  if (progress.stage === 'failed' || !progress.imported) {
    const failed = progress.error ?? t('importing.not_imported', { file: file.name })
    // What it created before it failed is kept, and can be undone.
    toast.error(creating ? t('importing.failed_kept', { failure: failed }) : failed, { id })
    return null
  }
  return { toast: id, imported: progress.imported, coverage: progress.coverage ?? null }
}

/** Uploads a ZIP and starts the import of it, giving `tell` how far that is. */
async function sendAndStart(file: File, start: (upload_id: string) => Promise<ImportProgress>, tell: (stage: string) => void): Promise<ImportProgress> {
  // Asked again: another ZIP may have begun to upload since a check left its own.
  const refused = whyNotSent(file, 'importing.still_uploading')
  if (refused) throw new OperationError('conflict', refused)
  const uploadId = await send(file, tell)
  tell(t('importing.reading'))
  return start(uploadId)
}

/**
 * Starts the import of an upload that a check left. Null if there is nothing
 * to start it from: an upload is kept for an hour, and gives way to a newer
 * one of the same person.
 */
async function startLeft(uploadId: string, start: (upload_id: string) => Promise<ImportProgress>): Promise<ImportProgress | null> {
  try {
    return await start(uploadId)
  } catch (caught) {
    if (caught instanceof OperationError && caught.kind === 'not_found') return null
    throw caught
  }
}

/** How far a running import has got, as the toast tells it. */
export function stageOf(progress: ImportProgress): string {
  const lines = []
  switch (progress.stage) {
    case 'reading':
      lines.push(t('importing.reading'))
      break
    case 'creating':
      lines.push(t('importing.creating', { done: progress.done, total: progress.total }))
      break
    case 'writing':
      lines.push(t('importing.writing', { done: progress.done, total: progress.total }))
      break
    case 'linking':
      lines.push(t('importing.linking', { done: progress.done, total: progress.total }))
      break
  }
  // What will not come across is told as soon as it is known.
  const tooLarge = progress.coverage ? tooLargeLine(progress.coverage) : ''
  if (tooLarge) lines.push(tooLarge)
  return lines.join('\n')
}
