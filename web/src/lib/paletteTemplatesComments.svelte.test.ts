import { flushSync } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import type { Area, Comment, Entry, Member, OfferedTemplate, Thread } from './operations.gen'

// The palette reads where the person is from the address, which a test has no browser for.
vi.hoisted(() => {
  vi.stubGlobal('location', { pathname: '/p/p1/runbook', search: '', hash: '', origin: 'https://turtle.example' })
  vi.stubGlobal('window', { addEventListener() {} })
  vi.stubGlobal('history', { pushState() {} })
})
const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
const toast = vi.hoisted(() => Object.assign(vi.fn(), { error: vi.fn() }))
vi.mock('svelte-sonner', () => ({ toast }))

import { navigation } from './navigation.svelte'
import { OperationError } from './ops'
import { commandPalette } from './palette.svelte'
import { session } from './session.svelte'

const area = { id: 'a1', name: 'Engineering', role: 'write', personal: false } as Area
const entry = (template: Entry['template'] = null) =>
  ({ id: 'p1', kind: 'page', title: 'Runbook', role: 'write', own_grants: false, template, children: [] }) as Entry
const offeredTemplate = (id: string, title: string, template: 'area' | 'workspace', area_name = 'Engineering'): OfferedTemplate => ({
  id,
  title,
  template,
  area_id: 'a1',
  area_name,
  is_default: false,
})
const written = (text: string, author = 'Ada'): Comment =>
  ({
    id: `c-${text}`,
    deleted: false,
    author: { kind: 'member', id: 'm1', name: author },
    markdown: text,
    paragraphs: [[{ kind: 'text', text, bold: false, italic: false, code: false, strike: false }]],
    may_delete: false,
    written_at: 0,
  }) as Comment
const thread = (id: string, comments: Comment[], may_resolve = true): Thread => ({ id, comments, may_resolve })

/** What the operations answer; a test sets what there is. */
let page = entry()
let templates: OfferedTemplate[] = []
let threads: Thread[] = []
let refused: Partial<Record<string, OperationError>> = {}

/** The input each call of an operation was made with. */
const calls = (operation: string) => call.mock.calls.filter(([name]) => name === operation).map(([, input]) => input as unknown)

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
    options: () => palette.groups.flatMap(group => group.options.map(option => (option.detail ? `${option.name} | ${option.detail}` : option.name))),
  }
}

/** The palette of someone on the Page as the test has set it up. */
async function searching(member: Pick<Member, 'guest' | 'workspace_admin'> = { guest: false, workspace_admin: false }) {
  session.signedIn(member as Member)
  await navigation.refreshAreas()
  await navigation.loadTree(area.id)
  call.mockClear()
  return field()
}

beforeEach(() => {
  vi.clearAllMocks()
  page = entry()
  templates = []
  threads = []
  refused = {}
  call.mockImplementation(async (operation: string, input: { title?: string }) => {
    const refusal = refused[operation]
    if (refusal) throw refusal
    if (operation === 'list_areas') return { areas: [area] }
    if (operation === 'get_tree') return { entries: [page] }
    if (operation === 'list_templates') return { templates }
    if (operation === 'list_comments') return { threads, resolved_left_out: 0 }
    if (operation === 'create_page') return { id: 'new', kind: 'page', title: input.title, children: [] }
    return {}
  })
})

test('a new Page from a Template asks for the Template, then for the title, and starts beneath the open Page', async () => {
  templates = [offeredTemplate('t1', 'Retrospective', 'area'), offeredTemplate('t2', 'Decision record', 'workspace', 'Handbook')]
  const field = await searching()

  await field.take('>new page from a template')
  expect(calls('list_templates')).toEqual([{ area_id: 'a1' }])
  expect(field.palette.step?.label).toBe('Start from')
  expect(field.options()).toEqual(['Retrospective | Template of this Area', 'Decision record (in Handbook) | Template of the whole Workspace'])

  await field.take('decision')
  expect(field.palette.step).toMatchObject({ kind: 'text', label: 'Title of the new Page beneath Runbook' })
  expect(calls('create_page')).toEqual([])

  await field.take(' Which queue ')
  expect(calls('create_page')).toEqual([{ area_id: 'a1', parent_id: 'p1', title: 'Which queue', template_id: 't2' }])
  expect(field.palette.active).toBe(false)
})

test('at the top of the Area it starts there', async () => {
  templates = [offeredTemplate('t1', 'Retrospective', 'area')]
  const field = await searching()

  await field.take('>new page at the top from a template')
  await field.press('Enter')
  expect(field.palette.step).toMatchObject({ kind: 'text', label: 'Title of the new Page in Engineering' })

  await field.take('March')
  expect(calls('create_page')).toEqual([{ area_id: 'a1', parent_id: undefined, title: 'March', template_id: 't1' }])
})

test('Escape steps back from the title to the Templates, and from there to the commands', async () => {
  templates = [offeredTemplate('t1', 'Retrospective', 'area'), offeredTemplate('t2', 'Decision record', 'workspace')]
  const field = await searching()
  await field.take('>from a template beneath')
  await field.take('retro')
  field.type('March')

  await field.press('Escape')
  expect(field.palette.step?.label).toBe('Start from')
  expect(field.value).toBe('retro')

  await field.press('Escape')
  expect(field.palette.step).toBeNull()
  expect(field.value).toBe('>from a template beneath')
  expect(calls('create_page')).toEqual([])
})

test('where there is no Template to start from, the palette says so and creates nothing', async () => {
  const field = await searching()
  await field.take('>new page from a template')

  expect(field.palette.step).toMatchObject({ kind: 'choice', choices: [], empty: 'There is no Template to start from here.' })
  await field.press('Enter')
  expect(calls('create_page')).toEqual([])
})

test('Templates that cannot be listed are said in the palette, not taken for none', async () => {
  refused = { list_templates: new OperationError('not_found', 'There is no such Area.') }
  const field = await searching()
  await field.take('>new page from a template')

  expect(field.palette.error).toBe('There is no such Area.')
  expect(field.palette.step).toBeNull()
  expect(calls('create_page')).toEqual([])
})

test('a title that is refused is said in the palette, and the Template stays chosen', async () => {
  templates = [offeredTemplate('t1', 'Retrospective', 'area')]
  refused = { create_page: new OperationError('invalid_input', 'Enter a title.') }
  const field = await searching()
  await field.take('>new page from a template')
  await field.press('Enter')
  await field.press('Enter')

  expect(field.palette.error).toBe('Enter a title.')
  expect(field.palette.step?.kind).toBe('text')
})

test('making the open Page a Template of its Area runs at once and loads the tree again', async () => {
  const field = await searching()
  await field.take('>make a template of this area')

  await vi.waitFor(() => expect(calls('get_tree')).toEqual([{ area_id: 'a1' }]))
  expect(calls('set_template')).toEqual([{ page_id: 'p1', template: 'area' }])
  expect(field.palette.active).toBe(false)
})

test('a Workspace Admin makes it a Template of the whole Workspace', async () => {
  const field = await searching({ guest: false, workspace_admin: true })
  await field.take('>template of the whole workspace')

  await vi.waitFor(() => expect(calls('set_template')).toEqual([{ page_id: 'p1', template: 'workspace' }]))
})

test('a Template stops being one', async () => {
  page = entry('area')
  const field = await searching()
  await field.take('>stop being a template')

  await vi.waitFor(() => expect(calls('set_template')).toEqual([{ page_id: 'p1', template: null }]))
})

test('a Page that could not be made a Template is said in a toast, by its title', async () => {
  refused = { set_template: new Error('offline') as OperationError }
  const field = await searching()
  await field.take('>make a template of this area')

  await vi.waitFor(() => expect(toast.error).toHaveBeenCalledWith('Runbook could not be changed. Try again.'))
})

test('commenting on the Page asks for the text and starts a Thread about the whole Page', async () => {
  const field = await searching()
  await field.take('>comment on this page')
  expect(field.palette.step).toMatchObject({ kind: 'text', label: 'Write a Comment' })

  await field.take('Is step 3 still right?')
  expect(calls('add_comment')).toEqual([{ page_id: 'p1', text: 'Is step 3 still right?', thread_id: null }])
  expect(field.palette.active).toBe(false)
})

test('an empty Comment is refused in the palette, in the words of the operation', async () => {
  refused = { add_comment: new OperationError('invalid_input', 'Write something first.') }
  const field = await searching()
  await field.take('>comment on this page')
  await field.press('Enter')

  expect(field.palette.error).toBe('Write something first.')
  expect(field.palette.step?.kind).toBe('text')
})

test('resolving a Thread asks which of the open Threads the person may resolve, shown by how they begin', async () => {
  threads = [
    thread('th1', [written('Is step 3 still right?'), written('Yes.', 'Linus')]),
    thread('th2', [written('Not mine to resolve')], false),
    { ...thread('th3', [written('Settled last week')]), resolved_at: 1 },
    thread('th4', [written('The rollback section repeats itself and could lose its second half, which says the same as the first in other words.', 'Linus')]),
  ]
  const field = await searching()

  await field.take('>resolve a thread')
  expect(calls('list_comments')).toEqual([{ page_id: 'p1', include_resolved: false }])
  expect(field.palette.step?.label).toBe('Resolve a Thread')
  expect(field.options()).toEqual([
    'Is step 3 still right? | Ada',
    'The rollback section repeats itself and could lose its second half, which says t… | Linus',
  ])

  await field.take('rollback')
  expect(calls('resolve_thread')).toEqual([{ page_id: 'p1', thread_id: 'th4' }])
  expect(field.palette.active).toBe(false)
})

test('a Thread whose first Comment was deleted is shown as that', async () => {
  threads = [thread('th1', [{ ...written(''), deleted: true, author: null, paragraphs: [] }, written('Agreed.', 'Linus')])]
  const field = await searching()
  await field.take('>resolve a thread')

  expect(field.options()).toEqual(['This Comment was deleted.'])
})

test('where no open Thread is the person’s to resolve, the palette says so', async () => {
  threads = [thread('th2', [written('Not mine to resolve')], false)]
  const field = await searching()
  await field.take('>resolve a thread')

  expect(field.palette.step).toMatchObject({ kind: 'choice', choices: [], empty: 'There is no open Thread here that you may resolve.' })
})

test('Threads that cannot be listed are said in the palette, which stays at the commands', async () => {
  refused = { list_comments: new OperationError('not_found', 'There is no such Page.') }
  const field = await searching()
  await field.take('>resolve a thread')

  expect(field.palette.error).toBe('There is no such Page.')
  expect(field.palette.step).toBeNull()
  expect(field.value).toBe('>resolve a thread')
})

test('Escape while a title is being sent does not step back to the Templates', async () => {
  templates = [offeredTemplate('t1', 'Retrospective', 'area')]
  const field = await searching()
  await field.take('>new page from a template')
  await field.press('Enter')
  let answer!: (created: unknown) => void
  call.mockImplementationOnce(() => new Promise(resolve => (answer = resolve)))
  field.type('March')
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)

  field.palette.keydown({ key: 'Escape', preventDefault() {} } as KeyboardEvent)
  expect(field.palette.step?.kind).toBe('text')

  answer({ id: 'new', kind: 'page', title: 'March', children: [] })
  await vi.waitFor(() => expect(field.palette.active).toBe(false))
})

test('a Comment refused after the palette was left is said in a toast, and the field is left alone', async () => {
  const field = await searching()
  await field.take('>comment on this page')
  let refuse!: (refusal: Error) => void
  call.mockImplementationOnce(() => new Promise((_, reject) => (refuse = reject)))
  field.type('Is step 3 still right?')
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  field.palette.cancel()
  field.type('deploy')

  refuse(new OperationError('not_found', 'There is no such Page.'))
  await vi.waitFor(() => expect(toast.error).toHaveBeenCalledWith('There is no such Page.'))
  expect(field.palette.error).toBeNull()
  expect(field.value).toBe('deploy')
  expect(field.finished).not.toHaveBeenCalled()
})

test('Threads that cannot be listed say nothing once the palette was left meanwhile', async () => {
  refused = { list_comments: new OperationError('not_found', 'There is no such Page.') }
  const field = await searching()
  field.type('>resolve a thread')
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  field.palette.cancel()
  await vi.waitFor(() => expect(field.palette.busy).toBe(false))

  expect(field.palette.error).toBeNull()
})

test('a Thread is cut by characters, so an emoji at the cut stays whole', async () => {
  threads = [thread('th1', [written(`${'a'.repeat(79)}😀 and more after it`)])]
  const field = await searching()
  await field.take('>resolve a thread')

  expect(field.options()).toEqual([`${'a'.repeat(79)}😀… | Ada`])
})
