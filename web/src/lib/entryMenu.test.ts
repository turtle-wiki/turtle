import { beforeEach, expect, test, vi } from 'vitest'
import { canManageAccess, copyLink, duplicateTitle, entryMenuItems, makesWorkspaceTemplates } from './entryMenu'

const toast = vi.hoisted(() => vi.fn())
vi.mock('svelte-sonner', () => ({ toast }))

beforeEach(() => toast.mockClear())

test('with Write or Admin, a Page offers creating beneath it, renaming, duplicating, moving, importing beneath it, making it a Template, copying its link, exporting it as a PDF or as Markdown and moving it to the Trash', () => {
  const all = ['new-page', 'new-folder', 'rename', 'duplicate', 'move', 'import-markdown', 'import-confluence', 'make-template', 'copy-link', 'export-pdf', 'export-markdown', 'trash']
  expect(entryMenuItems('page', 'write')).toEqual(all)
  expect(entryMenuItems('page', 'admin')).toEqual(all)
})

test('with only Read, a Page offers copying its link and exporting', () => {
  expect(entryMenuItems('page', 'read')).toEqual(['copy-link', 'export-pdf', 'export-markdown'])
})

test('a Folder has no address of its own, so it offers no link', () => {
  expect(entryMenuItems('folder', 'write')).toEqual(['new-page', 'new-folder', 'rename', 'move', 'import-markdown', 'import-confluence', 'export-pdf', 'export-markdown', 'trash'])
  expect(entryMenuItems('folder', 'read')).toEqual(['export-pdf', 'export-markdown'])
})

test('someone reading a Public Turtle without an account gets no Markdown export, which needs signing in', () => {
  expect(entryMenuItems('page', 'read', { signedIn: false })).toEqual(['copy-link', 'export-pdf'])
  expect(entryMenuItems('folder', 'read', { signedIn: false })).toEqual(['export-pdf'])
})

const page = { id: 'p1', title: 'Deploying to production' }

test('copying a link puts the Page’s full address on the clipboard and says so', async () => {
  const writeText = vi.fn(async () => {})
  await copyLink(page, 'https://turtle.example', { writeText })
  expect(writeText).toHaveBeenCalledWith('https://turtle.example/p/p1/deploying-to-production')
  expect(toast).toHaveBeenCalledWith('Link copied', { description: 'Deploying to production' })
})

test('when the clipboard refuses, the address is shown so it can be copied by hand', async () => {
  const writeText = vi.fn(async () => Promise.reject(new Error('denied')))
  await copyLink(page, 'https://turtle.example', { writeText })
  expect(toast).toHaveBeenCalledWith('The link could not be copied. Copy it from here.', {
    description: 'https://turtle.example/p/p1/deploying-to-production',
  })
})

test('without a clipboard at all, the address is shown as well', async () => {
  await copyLink(page, 'https://turtle.example', undefined)
  expect(toast).toHaveBeenCalledWith('The link could not be copied. Copy it from here.', {
    description: 'https://turtle.example/p/p1/deploying-to-production',
  })
})

test('an Admin of the Area manages access to any Entry, an Admin of an Entry only once it has its own', () => {
  const area = { role: 'admin' as const, partial: false, personal: false }
  expect(canManageAccess({ role: 'admin', own_grants: false }, area)).toBe(true)
  const someOfIt = { role: 'read' as const, partial: true, personal: false }
  expect(canManageAccess({ role: 'admin', own_grants: false }, someOfIt)).toBe(false)
  expect(canManageAccess({ role: 'admin', own_grants: true }, someOfIt)).toBe(true)
  expect(canManageAccess({ role: 'admin', own_grants: false }, { ...area, personal: true })).toBe(false)
  expect(entryMenuItems('folder', 'admin', { managesAccess: true })).toContain('access')
  expect(entryMenuItems('folder', 'admin')).not.toContain('access')
})

test('an Admin of the whole Area may share a Page or Folder, after copying its link', () => {
  expect(entryMenuItems('page', 'admin', { shares: true })).toEqual([
    'new-page', 'new-folder', 'rename', 'duplicate', 'move', 'import-markdown', 'import-confluence', 'make-template', 'copy-link', 'share', 'export-pdf', 'export-markdown', 'trash',
  ])
  expect(entryMenuItems('folder', 'admin', { shares: true })).toContain('share')
  expect(entryMenuItems('folder', 'admin')).not.toContain('share')
})

test('a Page is made a Template of its Area, and a Template stops being one', () => {
  const changing = (template: 'area' | 'workspace' | null, workspaceTemplates = false) =>
    entryMenuItems('page', 'write', { template, workspaceTemplates }).filter(item => item.endsWith('template'))
  expect(changing(null)).toEqual(['make-template'])
  expect(changing('area')).toEqual(['stop-template'])
  expect(entryMenuItems('page', 'read', { template: 'area' })).not.toContain('stop-template')
  expect(entryMenuItems('folder', 'write')).not.toContain('make-template')
})

test('only a Workspace Admin makes a Template of the whole Workspace, and changes one', () => {
  const changing = (template: 'area' | 'workspace' | null, workspaceTemplates: boolean) =>
    entryMenuItems('page', 'admin', { template, workspaceTemplates }).filter(item => item.endsWith('template'))
  expect(changing(null, true)).toEqual(['make-template', 'make-workspace-template'])
  expect(changing('area', true)).toEqual(['stop-template', 'make-workspace-template'])
  expect(changing('workspace', true)).toEqual(['make-template', 'stop-template'])
  expect(changing('workspace', false)).toEqual([])
  expect(makesWorkspaceTemplates(true, { personal: false })).toBe(true)
  expect(makesWorkspaceTemplates(true, { personal: true })).toBe(false)
  expect(makesWorkspaceTemplates(false, { personal: false })).toBe(false)
})

test('a copy is titled like its Page with the mark of a copy, the Page’s title shortened as far as it must be to fit', () => {
  expect(duplicateTitle('Weekly')).toBe('Weekly (copy)')
  const long = 'x'.repeat(200)
  expect(duplicateTitle(long)).toBe(`${'x'.repeat(193)} (copy)`)
})
