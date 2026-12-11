import { expect, test } from 'vitest'
import { runMessage, targetToSave, worked } from './backupTargets'

test('a run that pushed or found nothing new worked; any other did not', () => {
  expect(worked({ at: 1, outcome: 'pushed', commit: 'abc' })).toBe(true)
  expect(worked({ at: 1, outcome: 'unchanged', commit: 'abc' })).toBe(true)
  expect(worked({ at: 1, outcome: 'access_refused', commit: null })).toBe(false)
  expect(worked({ at: 1, outcome: 'failed', commit: null })).toBe(false)
})

test('a run is told with its commit shortened as Git shows it, and who set it up', () => {
  const run = { at: 1, outcome: 'pushed' as const, commit: '0123456789abcdef0123456789abcdef01234567' }
  expect(runMessage(run, 'Ada')).toEqual({ key: 'backup_screen.outcome_pushed', values: { commit: '0123456', name: 'Ada' } })
  expect(runMessage({ at: 1, outcome: 'set_by_no_admin', commit: null }, 'Ada')).toEqual({
    key: 'backup_screen.outcome_set_by_no_admin',
    values: { commit: '', name: 'Ada' },
  })
})

test('an empty token field keeps the token that is set, and an empty branch takes the default', () => {
  expect(targetToSave(' https://github.com/team/wiki.git ', '', '  ')).toEqual({ address: 'https://github.com/team/wiki.git' })
  expect(targetToSave('https://github.com/team/wiki.git', ' backup ', ' ghp_x ')).toEqual({
    address: 'https://github.com/team/wiki.git',
    branch: 'backup',
    access_token: 'ghp_x',
  })
})
