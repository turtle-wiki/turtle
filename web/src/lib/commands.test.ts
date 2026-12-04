import { describe, expect, it } from 'vitest'
import {
  availableCommands,
  commandFilter,
  COMMANDS,
  listCommands,
  matches,
  readRecent,
  rememberRun,
  type Command,
  type CommandId,
  type Here,
} from './commands'
import { OPERATIONS } from './operations.gen'

const ids = (commands: readonly Command[]) => commands.map(command => command.id)

const member = { guest: false, workspace_admin: false }
const admin = { guest: false, workspace_admin: true }
const guest = { guest: true, workspace_admin: false }

const PAGE_CHANGES: CommandId[] = ['new-page', 'new-folder', 'rename', 'move', 'add-tag', 'trash']

describe('every command', () => {
  it('runs an operation of the catalogue that MCP exposes', () => {
    for (const command of COMMANDS) {
      const operation = OPERATIONS[command.operation]
      expect(operation, `${command.id} runs ${command.operation}, which is no operation`).toBeDefined()
      expect(operation.browser_only, `${command.id} runs ${command.operation}, which MCP does not expose`).toBe(false)
    }
  })

  it('has an ID of its own', () => {
    expect(new Set(ids(COMMANDS)).size).toBe(COMMANDS.length)
  })
})

describe('the commands offered', () => {
  it('are none for someone reading a Public Turtle without an account', () => {
    const here: Here = { member: null, area: { role: 'read', personal: false }, page: { role: 'read' } }
    expect(availableCommands(here)).toEqual([])
  })

  it('on a Page with Write: the Page, then its Area, then the Workspace', () => {
    const here: Here = { member, area: { role: 'write', personal: false }, page: { role: 'write' } }
    expect(ids(availableCommands(here))).toEqual([
      'new-page',
      'new-folder',
      'rename',
      'move',
      'add-tag',
      'export-markdown',
      'export-pdf',
      'copy-markdown',
      'trash',
      'new-page-at-top',
      'new-folder-at-top',
      'export-area-markdown',
      'new-area',
      'new-quick-note',
      'change-language',
    ])
  })

  it('with Read on the open Page hold nothing that changes it, and only exports of it', () => {
    const here: Here = { member, area: { role: 'read', personal: false }, page: { role: 'read' } }
    const offered = ids(availableCommands(here))
    for (const id of [...PAGE_CHANGES, 'new-page-at-top', 'new-folder-at-top', 'rename-area'] as CommandId[]) {
      expect(offered).not.toContain(id)
    }
    expect(offered).toEqual(expect.arrayContaining(['export-markdown', 'export-pdf', 'copy-markdown', 'export-area-markdown']))
  })

  it('follow the Role on the Page, not on its Area, where the two differ', () => {
    const here: Here = { member, area: { role: 'read', personal: false }, page: { role: 'write' } }
    const offered = ids(availableCommands(here))
    expect(offered).toEqual(expect.arrayContaining(PAGE_CHANGES))
    expect(offered).not.toContain('new-page-at-top')
  })

  it('rename the Area for its Admin only, and never a Personal Area', () => {
    const area = (role: 'read' | 'write' | 'admin', personal = false) =>
      ids(availableCommands({ member, area: { role, personal } }))
    expect(area('admin')).toContain('rename-area')
    expect(area('write')).not.toContain('rename-area')
    expect(area('admin', true)).not.toContain('rename-area')
  })

  it('hold neither a new Area nor a Quick Note for a Guest, nor what is reserved for a Workspace Admin', () => {
    expect(ids(availableCommands({ member: guest }))).toEqual(['change-language'])
  })

  it('invite and create Groups for a Workspace Admin only', () => {
    expect(ids(availableCommands({ member }))).toEqual(['new-area', 'new-quick-note', 'change-language'])
    expect(ids(availableCommands({ member: admin }))).toEqual([
      'new-area',
      'new-quick-note',
      'change-language',
      'invite-member',
      'create-group',
    ])
  })
})

describe('the field', () => {
  it('lists commands once it starts with >, and what follows filters them', () => {
    expect(commandFilter('>')).toBe('')
    expect(commandFilter('>ren')).toBe('ren')
    expect(commandFilter('> new page')).toBe(' new page')
  })

  it('finds Pages otherwise, a > later on included', () => {
    expect(commandFilter('')).toBeNull()
    expect(commandFilter('deploy')).toBeNull()
    expect(commandFilter(' >deploy')).toBeNull()
    expect(commandFilter('a > b')).toBeNull()
  })
})

describe('a name', () => {
  it('matches every word typed, anywhere in it, whatever the case', () => {
    expect(matches('New Page beneath…', 'page new')).toBe(true)
    expect(matches('New Page beneath…', 'NEATH')).toBe(true)
    expect(matches('New Page beneath…', '  ')).toBe(true)
    expect(matches('New Page beneath…', 'new folder')).toBe(false)
  })
})

describe('the commands listed', () => {
  const available = availableCommands({ member: admin })
  const names: Record<string, string> = {
    'new-area': 'New Area…',
    'new-quick-note': 'New Quick Note…',
    'change-language': 'Change the language…',
    'invite-member': 'Invite a Member…',
    'create-group': 'Create a Group…',
  }
  const nameOf = (command: Command) => names[command.id]

  it('with nothing typed come in their fixed order', () => {
    expect(ids(listCommands(available, '', nameOf, []).rest)).toEqual(ids(available))
  })

  it('with nothing typed start with those run last, the newest first, and the rest follow', () => {
    const listed = listCommands(available, ' ', nameOf, ['create-group', 'change-language'])
    expect(ids(listed.recent)).toEqual(['create-group', 'change-language'])
    expect(ids(listed.rest)).toEqual(['new-area', 'new-quick-note', 'invite-member'])
  })

  it('leave out a command run last that is not available here', () => {
    const listed = listCommands(available, '', nameOf, ['rename', 'invite-member'])
    expect(ids(listed.recent)).toEqual(['invite-member'])
  })

  it('start with at most five run last', () => {
    const more = availableCommands({ member: admin, area: { role: 'write', personal: false }, page: { role: 'write' } })
    const recent: CommandId[] = ['rename', 'move', 'trash', 'add-tag', 'new-area', 'create-group']
    expect(ids(listCommands(more, '', () => '', recent).recent)).toEqual(recent.slice(0, 5))
  })

  it('once something is typed are those whose name matches it, in their fixed order', () => {
    const listed = listCommands(available, 'new', nameOf, ['new-quick-note'])
    expect(ids(listed.recent)).toEqual([])
    expect(ids(listed.rest)).toEqual(['new-area', 'new-quick-note'])
  })
})

describe('the commands run last', () => {
  it('put the one that ran first, once', () => {
    expect(rememberRun(['rename', 'move'], 'move')).toEqual(['move', 'rename'])
    expect(rememberRun([], 'trash')).toEqual(['trash'])
  })

  it('are read back from the browser, without what is no command', () => {
    expect(readRecent(JSON.stringify(['move', 'gone', 3, 'trash']))).toEqual(['move', 'trash'])
    expect(readRecent(null)).toEqual([])
    expect(readRecent('{not json')).toEqual([])
    expect(readRecent('{"move": 1}')).toEqual([])
  })
})
