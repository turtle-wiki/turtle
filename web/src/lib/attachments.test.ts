import { beforeEach, expect, test, vi } from 'vitest'
import { attach, base64Of, fileSize } from './attachments'
import { OperationError } from './ops'

const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
const session = vi.hoisted(() => ({ limits: { attachment_bytes: 4, import_bytes: 200 * 1024 * 1024 } as { attachment_bytes: number; import_bytes: number } | null }))
vi.mock('./session.svelte', () => ({ session }))

beforeEach(() => {
  vi.clearAllMocks()
  session.limits = { attachment_bytes: 4, import_bytes: 200 * 1024 * 1024 }
})

test('a size reads in bytes, KB or MB, as people read file sizes', () => {
  expect(fileSize(0)).toBe('0 bytes')
  expect(fileSize(1)).toBe('1 byte')
  expect(fileSize(1023)).toBe('1023 bytes')
  expect(fileSize(1536)).toBe('1.5 KB')
  expect(fileSize(25 * 1024 * 1024)).toBe('25 MB')
  expect(fileSize(10 * 1024 * 1024 + 300 * 1024)).toBe('10.3 MB')
})

test('content is sent in base64', () => {
  expect(base64Of(new TextEncoder().encode('hello'))).toBe('aGVsbG8=')
  expect(base64Of(new Uint8Array())).toBe('')
})

test('large content is encoded whole, beyond what one call of the browser can take', () => {
  const large = new Uint8Array(300_000).fill(97)
  expect(base64Of(large)).toBe('YWFh'.repeat(100_000))
})

test('a file up to the limit is attached in base64', async () => {
  call.mockResolvedValue({ id: 'at1' })

  await attach('p1', new File(['hell'], 'note.txt'))

  expect(call).toHaveBeenCalledWith('attach_file', { page_id: 'p1', name: 'note.txt', content: 'aGVsbA==' })
})

test('a file larger than this Turtle accepts is refused before it is sent, saying what to do', async () => {
  const attaching = attach('p1', new File(['hello'], 'note.txt'))

  await expect(attaching).rejects.toEqual(
    new OperationError(
      'invalid_input',
      'note.txt is 5 bytes, larger than 4 bytes, the most this Turtle accepts for one file. Choose a smaller file, or ask whoever runs Turtle to raise the limit with TURTLE_MAX_ATTACHMENT_MB.',
    ),
  )
  expect(call).not.toHaveBeenCalled()
})

test('before the limits are known, the server decides', async () => {
  session.limits = null
  call.mockResolvedValue({ id: 'at1' })

  await attach('p1', new File(['hello'], 'note.txt'))

  expect(call).toHaveBeenCalled()
})
