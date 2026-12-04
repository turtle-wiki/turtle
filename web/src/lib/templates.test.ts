import { afterEach, expect, test, vi } from 'vitest'
import { groupTemplates, setTemplate, templatesFor } from './templates'

afterEach(() => vi.unstubAllGlobals())

function answering(status: number, body: unknown) {
  const fetch = vi.fn(async () => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } }))
  vi.stubGlobal('fetch', fetch)
  return fetch
}

const runbook = { id: 't1', title: 'Runbook', template: 'area' as const, area_id: 'a1', area_name: 'Engineering' }
const record = { id: 't2', title: 'Decision record', template: 'workspace' as const, area_id: 'a2', area_name: 'Handbook' }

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
