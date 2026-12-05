import { afterEach, expect, test, vi } from 'vitest'
import { groupTemplates, setDefaultTemplate, setTemplate, startsFrom, templateSent, templatesFor } from './templates'

afterEach(() => vi.unstubAllGlobals())

function answering(status: number, body: unknown) {
  const fetch = vi.fn(async () => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } }))
  vi.stubGlobal('fetch', fetch)
  return fetch
}

const runbook = { id: 't1', title: 'Runbook', template: 'area' as const, area_id: 'a1', area_name: 'Engineering', is_default: false }
const record = { id: 't2', title: 'Decision record', template: 'workspace' as const, area_id: 'a2', area_name: 'Handbook', is_default: false }

test('the Templates an Area offers are listed for it', async () => {
  const fetch = answering(200, { templates: [runbook, record] })

  expect(await templatesFor('a1')).toEqual([runbook, record])
  expect(fetch).toHaveBeenCalledWith('/api/list_templates', expect.objectContaining({ body: JSON.stringify({ area_id: 'a1' }) }))
})

test('when the Templates cannot be listed, none are offered and a Page can still be created empty', async () => {
  answering(500, { error: 'internal', message: 'Something went wrong.' })

  expect(await templatesFor('a1')).toEqual([])
})

test('the Area’s own Templates are told apart from those of the whole Workspace', () => {
  expect(groupTemplates([runbook, record])).toEqual({ area: [runbook], workspace: [record] })
})

test('stopping a Page being a Template sends null', async () => {
  const fetch = answering(200, { id: 'p1' })

  await setTemplate('p1', null)

  expect(fetch).toHaveBeenCalledWith('/api/set_template', expect.objectContaining({ body: JSON.stringify({ page_id: 'p1', template: null }) }))
})

test('a new Page starts from the Area’s default Template, and empty where there is none', () => {
  expect(startsFrom([runbook, { ...record, is_default: true }])).toBe('t2')
  expect(startsFrom([runbook, record])).toBe('')
  expect(startsFrom([])).toBe('')
})

test('choosing no default Template for an Area sends null', async () => {
  const fetch = answering(200, { id: 'a1' })

  await setDefaultTemplate('a1', 't1')
  await setDefaultTemplate('a1', null)

  expect(fetch).toHaveBeenCalledWith('/api/set_default_template', expect.objectContaining({ body: JSON.stringify({ area_id: 'a1', template_id: 't1' }) }))
  expect(fetch).toHaveBeenLastCalledWith('/api/set_default_template', expect.objectContaining({ body: JSON.stringify({ area_id: 'a1', template_id: null }) }))
})

test('a Template mark sent to an open Page is read as what the Page is a Template for', () => {
  const sent = (mark: string) => new TextEncoder().encode(mark)

  expect(templateSent(sent('"area"'))).toBe('area')
  expect(templateSent(sent('"workspace"'))).toBe('workspace')
  expect(templateSent(sent('null'))).toBeNull()
})

test('a Template mark that cannot be read changes nothing', () => {
  const sent = (mark: string) => new TextEncoder().encode(mark)

  expect(templateSent(sent('"everyone"'))).toBeUndefined()
  expect(templateSent(sent('{'))).toBeUndefined()
  expect(templateSent(new Uint8Array())).toBeUndefined()
})
