/*
 * Attachments: images and files that belong to a Page. They are sent to
 * Turtle in base64 through attach_file, and fetched back from their `url`.
 * A file larger than this Turtle accepts is refused before it is sent.
 */
import { locale, t } from './i18n.svelte'
import { call, OperationError } from './ops'
import type { Attachment } from './operations.gen'
import { session } from './session.svelte'

/** "1.5 KB", "25 MB": a size as people read it. */
export function fileSize(bytes: number): string {
  const KB = 1024
  const MB = KB * 1024
  // Written as the language writes numbers, but without grouping, as sizes are: "1023 bytes", "1,5 KB".
  const written = (amount: number) => new Intl.NumberFormat(locale(), { maximumFractionDigits: 1, useGrouping: false }).format(amount)
  if (bytes < KB) return t('attachments.size_bytes', { count: bytes, size: written(bytes) })
  const GB = MB * 1024
  const [amount, unit] = bytes < MB ? [bytes / KB, 'KB'] : bytes < GB ? [bytes / MB, 'MB'] : [bytes / GB, 'GB']
  return `${written(Number(amount.toFixed(1)))} ${unit}`
}

/** The content in base64. Encoded in slices, since one call can only take so many arguments. */
export function base64Of(content: Uint8Array): string {
  const SLICE = 0x8000
  let binary = ''
  for (let at = 0; at < content.length; at += SLICE) {
    binary += String.fromCharCode(...content.subarray(at, at + SLICE))
  }
  return btoa(binary)
}

/** Attaches a file to a Page. A file larger than this Turtle accepts fails at once, with what to do. */
export async function attach(pageId: string, file: File): Promise<Attachment> {
  const limit = session.limits?.attachment_bytes
  if (limit !== undefined && file.size > limit) {
    throw new OperationError(
      'invalid_input',
      t('attachments.too_large', { name: file.name || t('attachments.this_file'), size: fileSize(file.size), limit: fileSize(limit) }),
    )
  }
  const content = base64Of(new Uint8Array(await file.arrayBuffer()))
  return call('attach_file', { page_id: pageId, name: file.name || `image.${file.type.split('/')[1] ?? 'png'}`, content })
}
