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

const PAGE_CHANGES: CommandId[] = ['new-page', 'new-page-from-template', 'new-folder', 'rename', 'duplicate', 'move', 'make-template', 'add-tag', 'trash']

describe('every command', () => {
  it('runs an operation of the catalogue that MCP exposes, unless it opens a screen', () => {
    for (const command of COMMANDS) {
      if (command.operation === undefined) {
        expect(command.opens, `${command.id} neither runs an operation nor opens a screen`).toBeDefined()
        continue
      }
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
      'new-page-from-template',
      'new-folder',
      'rename',
      'duplicate',
      'move',
      'make-template',
      'add-tag',
      'comment',
      'resolve-thread',
      'export-markdown',
      'export-pdf',
      'copy-markdown',
      'trash',
      'new-page-at-top',
      'new-page-at-top-from-template',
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
    for (const id of [...PAGE_CHANGES, 'new-page-at-top', 'new-page-at-top-from-template', 'new-folder-at-top', 'rename-area'] as CommandId[]) {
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

  it('open the Area settings for an Admin of the whole Area, a Personal Area too', () => {
    const offered = (area: Here['area']) => ids(availableCommands({ member, area }))
    expect(offered({ role: 'admin', personal: false })).toContain('area-settings')
    expect(offered({ role: 'admin', personal: true })).toContain('area-settings')
    expect(offered({ role: 'admin', personal: false, partial: true })).not.toContain('area-settings')
    expect(offered({ role: 'write', personal: false })).not.toContain('area-settings')
    expect(offered({ role: 'read', personal: false })).not.toContain('area-settings')
    expect(ids(availableCommands({ member }))).not.toContain('area-settings')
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

describe('the Template commands offered', () => {
  const TEMPLATE_COMMANDS: CommandId[] = ['make-template', 'make-workspace-template', 'stop-template']
  const offered = (here: Here) => ids(availableCommands(here)).filter(id => TEMPLATE_COMMANDS.includes(id))
  const shared = { role: 'write', personal: false } as const

  it('make a Page that is none a Template of its Area, for whoever holds Write on it', () => {
    expect(offered({ member, area: shared, page: { role: 'write' } })).toEqual(['make-template'])
    expect(offered({ member, area: shared, page: { role: 'write', template: null } })).toEqual(['make-template'])
    expect(offered({ member, area: shared, page: { role: 'read' } })).toEqual([])
  })

  it('stop a Template of its Area being one', () => {
    expect(offered({ member, area: shared, page: { role: 'write', template: 'area' } })).toEqual(['stop-template'])
  })

  it('make one of the whole Workspace for a Workspace Admin only', () => {
    expect(offered({ member: admin, area: shared, page: { role: 'write' } })).toEqual(['make-template', 'make-workspace-template'])
    expect(offered({ member: admin, area: shared, page: { role: 'write', template: 'area' } })).toEqual(['make-workspace-template', 'stop-template'])
  })

  it('never make one of the whole Workspace in a Personal Area', () => {
    const personal = { role: 'admin', personal: true } as const
    expect(offered({ member: admin, area: personal, page: { role: 'admin' } })).toEqual(['make-template'])
  })

  it('change a Template of the whole Workspace for a Workspace Admin only', () => {
    expect(offered({ member, area: shared, page: { role: 'write', template: 'workspace' } })).toEqual([])
    expect(offered({ member: admin, area: shared, page: { role: 'write', template: 'workspace' } })).toEqual(['make-template', 'stop-template'])
  })

  it('start a new Page from a Template wherever a new Page can be created', () => {
    const from = (here: Here) => ids(availableCommands(here)).filter(id => id.includes('from-template'))
    expect(from({ member, area: shared, page: { role: 'write' } })).toEqual(['new-page-from-template', 'new-page-at-top-from-template'])
    expect(from({ member, area: { role: 'read', personal: false }, page: { role: 'write' } })).toEqual(['new-page-from-template'])
    expect(from({ member, area: shared })).toEqual(['new-page-at-top-from-template'])
    expect(from({ member, area: { role: 'read', personal: false }, page: { role: 'read' } })).toEqual([])
  })
})

describe('the Comment commands offered', () => {
  const COMMENT_COMMANDS: CommandId[] = ['comment', 'resolve-thread']
  const offered = (here: Here) => ids(availableCommands(here)).filter(id => COMMENT_COMMANDS.includes(id))
  const area = { role: 'read', personal: false } as const

  it('are both there on a Page for anyone signed in who reads it, a Guest included', () => {
    expect(offered({ member, area, page: { role: 'read' } })).toEqual(COMMENT_COMMANDS)
    expect(offered({ member: guest, area, page: { role: 'read' } })).toEqual(COMMENT_COMMANDS)
  })

  it('are not there without an open Page, nor without an account', () => {
    expect(offered({ member, area })).toEqual([])
    expect(offered({ member: null, area, page: { role: 'read' } })).toEqual([])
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
