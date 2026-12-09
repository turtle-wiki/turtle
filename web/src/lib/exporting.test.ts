import { beforeEach, expect, test, vi } from 'vitest'
import { exportPdfToFile, exportToFile } from './exporting'
import { OperationError } from './ops'

const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
const toast = vi.hoisted(() => Object.assign(vi.fn(), { error: vi.fn() }))
vi.mock('svelte-sonner', () => ({ toast }))

beforeEach(() => vi.clearAllMocks())

test('an export is asked for as a download, which the browser fetches under the name Turtle gives it', async () => {
  call.mockResolvedValue({ file_name: 'Runbook.zip', download_url: '/api/downloads/d1' })
  const fetchFile = vi.fn()

  await exportToFile({ area_id: 'a1', entry_id: 'p1' }, 'Runbook', fetchFile)

  expect(call).toHaveBeenCalledWith('export', { area_id: 'a1', entry_id: 'p1', as_download: true })
  expect(fetchFile).toHaveBeenCalledWith('Runbook.zip', '/api/downloads/d1')
})

test('when the export fails, nothing is saved and a toast says why', async () => {
  call.mockRejectedValue(new OperationError('not_found', 'There is no such Page or Folder.'))
  const save = vi.fn()

  await exportToFile({ area_id: 'a1', entry_id: 'p1' }, 'Runbook', save)

  expect(save).not.toHaveBeenCalled()
  expect(toast.error).toHaveBeenCalledWith('There is no such Page or Folder.')
})

test('a PDF Export is saved as a PDF under the name Turtle gives it, with the subtitle asked for', async () => {
  // "%PDF" in base64.
  call.mockResolvedValue({ file_name: 'Engineering.pdf', content: 'JVBERg==' })
  const save = vi.fn()

  await exportPdfToFile({ area_id: 'a1', subtitle: 'For on-call' }, save)

  expect(call).toHaveBeenCalledWith('export_pdf', { area_id: 'a1', subtitle: 'For on-call' })
  const [name, file] = save.mock.calls[0] as [string, Blob]
  expect(name).toBe('Engineering.pdf')
  expect(file.type).toBe('application/pdf')
  expect([...new Uint8Array(await file.arrayBuffer())]).toEqual([0x25, 0x50, 0x44, 0x46])
})

test('when a PDF Export fails, nothing is saved and the failure is left to the dialog that asked', async () => {
  call.mockRejectedValue(new OperationError('not_found', 'There is no such Area.'))
  const save = vi.fn()

  await expect(exportPdfToFile({ area_id: 'a1' }, save)).rejects.toThrow('There is no such Area.')

  expect(save).not.toHaveBeenCalled()
  expect(toast.error).not.toHaveBeenCalled()
})
