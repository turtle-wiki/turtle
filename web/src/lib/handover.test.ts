import { expect, test } from 'vitest'
import { handoverQuestion, handoverTargets } from './handover'
import type { Area } from './operations.gen'

const area = (name: string, extra: Partial<Area> = {}): Area => ({ id: name, name, role: 'admin', personal: false, partial: false, ...extra })

test('a Personal Area is handed over to an ordinary Area the Workspace Admin writes in, never to a Personal Area', () => {
  const areas = [
    area('Personal', { personal: true }),
    area('Sales'),
    area('Archive', { role: 'write' }),
    area('Handbook', { role: 'read' }),
    area('Board', { role: 'read', partial: true }),
  ]
  expect(handoverTargets(areas).map(target => target.name)).toEqual(['Archive', 'Sales'])
})

test('the question names the Member, the Area and the Folder it all goes into', () => {
  const question = handoverQuestion('Grace', area('Archive'))
  expect(question.title).toBe('Hand over Grace’s Personal Area to Archive?')
  expect(question.message).toContain('new Folder “Grace” at the top of Archive')
  expect(question.message).toContain('Trash included')
  expect(question.action).toBe('Hand over')
})
