/*
 * What a PDF Export asks for, as the dialog (PdfExportDialog.svelte) and the
 * command palette both ask it.
 */
import type { Input } from './ops'
import type { Entry } from './operations.gen'

/**
 * Whether a PDF Export of `entry` may leave out what is beneath it: a Page
 * with a Page or Folder beneath it in the tree the person sees. A Folder or
 * an Area is always exported whole.
 */
export function hasSubpages(entry: Entry | undefined): boolean {
  return entry?.kind === 'page' && entry.children.length > 0
}

/**
 * The input of a PDF Export of `target`, sending only what was chosen: a
 * subtitle that is not blank, a PDF Style, and subpages left out. Subpages
 * come along unless the choice says otherwise, so that is not sent.
 */
export function pdfExportInput(
  target: { area_id: string; entry_id?: string },
  chosen: { subtitle?: string; pdf_style_id?: string; include_subpages?: boolean },
): Input<'export_pdf'> {
  const subtitle = chosen.subtitle?.trim()
  return {
    area_id: target.area_id,
    ...(target.entry_id ? { entry_id: target.entry_id } : {}),
    ...(subtitle ? { subtitle } : {}),
    ...(chosen.pdf_style_id ? { pdf_style_id: chosen.pdf_style_id } : {}),
    ...(chosen.include_subpages === false ? { include_subpages: false } : {}),
  }
}
