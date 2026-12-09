/*
 * Exporting an Area or a Subtree. The ZIP of Markdown is made a download
 * that the browser fetches and saves itself, so neither Turtle nor this page
 * holds it whole in memory; the PDF comes in base64 and is saved from here.
 */
import { t } from './i18n.svelte'
import { call, type Input } from './ops'
import { reportFailure } from './toasts'

/**
 * Exports an Area, or the Subtree of an Entry in it, and has the browser
 * fetch and save the ZIP. A failure is reported in a toast that names
 * `title`, what was exported.
 */
export async function exportToFile(
  input: Omit<Input<'export'>, 'as_download'>,
  title: string,
  fetchFile: (name: string, url: string) => void = follow,
) {
  try {
    const { file_name, download_url } = await call('export', { ...input, as_download: true })
    // Always given with as_download; without it, the toast says it failed.
    if (!download_url) throw new Error()
    fetchFile(file_name, download_url)
  } catch (caught) {
    reportFailure(caught, t('exporting.failed', { title }))
  }
}

/**
 * Exports an Area, or the Subtree of an Entry in it, as a PDF and saves it.
 * A failure is thrown, for the dialog that asked to show.
 */
export async function exportPdfToFile(input: Input<'export_pdf'>, save: (name: string, file: Blob) => void = download) {
  const { file_name, content } = await call('export_pdf', input)
  save(file_name, fileOf(content, 'application/pdf'))
}

function fileOf(base64: string, type: string) {
  return new Blob([Uint8Array.from(atob(base64), c => c.charCodeAt(0))], { type })
}

/** Has the browser fetch and save what `url` gives, as a link to it would. */
function follow(name: string, url: string) {
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.click()
}

/** Hands a file to the browser to save, as a link to it would. */
function download(name: string, file: Blob) {
  const link = document.createElement('a')
  link.href = URL.createObjectURL(file)
  link.download = name
  link.click()
  // The browser has taken the file once the click is handled.
  setTimeout(() => URL.revokeObjectURL(link.href))
}
