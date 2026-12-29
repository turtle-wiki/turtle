import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, test } from 'vitest'
import { breakingChanges, kept, problems, refusal, written, type KeptOperation, type Snapshot } from './compatibility'
import type { Schema } from './generate-operations'

const text = { type: 'string' }
const object = (properties: Record<string, Schema>, required = Object.keys(properties)): Schema => ({ type: 'object', properties, required })

const createPage: KeptOperation = {
  name: 'create_page',
  browser_only: false,
  changes: true,
  input: object({ area_id: text, title: text, parent_id: { type: ['string', 'null'] } }, ['area_id', 'title']),
  output: object({ id: text, title: text }),
}
const listTags: KeptOperation = {
  name: 'list_tags',
  browser_only: false,
  changes: false,
  input: { type: 'object' },
  output: object({ tags: { type: 'array', items: { $ref: '#/$defs/Tag' } } }),
}
listTags.output.$defs = { Tag: object({ name: text, pages: { type: 'integer', format: 'uint32', minimum: 0 } }) }

/** What breaks when an operation's input or output goes from one schema to another. */
const input = (before: Schema, after: Schema) =>
  breakingChanges([{ ...createPage, input: before }], [{ ...createPage, input: after }])
const output = (before: Schema, after: Schema) =>
  breakingChanges([{ ...createPage, output: before }], [{ ...createPage, output: after }])

test('the same operations break nothing', () => {
  expect(breakingChanges([createPage, listTags], structuredClone([listTags, createPage]))).toEqual([])
})

test('a removed operation breaks, and so does a renamed one', () => {
  expect(breakingChanges([createPage, listTags], [createPage])).toEqual(['list_tags: the operation is gone'])
  expect(breakingChanges([listTags], [{ ...listTags, name: 'get_tags' }])).toEqual(['list_tags: the operation is gone'])
})

test('a renamed field breaks in the input and in the output, however deep it is', () => {
  const renamedInput = object({ area_id: text, name: text, parent_id: { type: ['string', 'null'] } }, ['area_id', 'name'])
  expect(input(createPage.input, renamedInput)).toEqual([
    'create_page: input.title is gone',
    'create_page: input.name is new and required',
  ])
  const renamed = structuredClone(listTags)
  renamed.output.$defs = { Tag: object({ label: text, pages: { type: 'integer', format: 'uint32', minimum: 0 } }) }
  expect(breakingChanges([listTags], [renamed])).toEqual(['list_tags: output.tags[].name is gone'])
})

test('a new required input breaks, and so does one that was optional', () => {
  const { properties } = createPage.input
  expect(input(createPage.input, object({ ...properties, reason: text }, ['area_id', 'title', 'reason']))).toEqual([
    'create_page: input.reason is new and required',
  ])
  expect(input(createPage.input, object(properties!, ['area_id', 'title', 'parent_id']))).toEqual([
    'create_page: input.parent_id is now required',
  ])
})

test('adding breaks nothing: an operation, an optional input, an output field, a value of a list', () => {
  const grown = structuredClone(createPage)
  grown.input.properties!.template_id = { type: ['string', 'null'] }
  grown.output.properties!.created_at = { type: 'integer', format: 'int64' }
  grown.output.required!.push('created_at')
  expect(breakingChanges([createPage], [grown, listTags])).toEqual([])

  const colors = (...values: string[]) => object({ color: { type: 'string', enum: values } })
  expect(input(colors('green'), colors('green', 'blue'))).toEqual([])
  expect(output(colors('green'), colors('green', 'blue'))).toEqual([])
})

test('descriptions and the names of types may change', () => {
  const described = (description: string, title: string) => ({ ...createPage, description, output: { ...createPage.output, title } })
  const before = kept([described('Makes a Page.', 'NewPage')])
  expect(before).toEqual(kept([described('Creates a Page.', 'PageMade')]))
  expect(JSON.stringify(before)).not.toContain('Makes a Page.')
})

test('a field called description or title is kept, unlike the words of a schema', () => {
  const [operation] = kept([{ ...createPage, description: '', output: object({ title: text, description: { type: 'string', description: 'Words.' } }) }])
  expect(operation.output.properties).toEqual({ title: text, description: text })
})

describe('what a field holds', () => {
  const field = (schema: Schema) => object({ field: schema })

  test('another type breaks both ways', () => {
    expect(input(field(text), field({ type: 'integer' }))).toEqual(['create_page: input.field no longer takes a string'])
    expect(output(field(text), field({ type: 'integer' }))).toEqual(['create_page: output.field may now be an integer'])
  })

  test('an input may take more and an output give less, never the reverse', () => {
    const maybe = field({ type: ['string', 'null'] })
    expect(input(field(text), maybe)).toEqual([])
    expect(input(maybe, field(text))).toEqual(['create_page: input.field no longer takes null'])
    expect(output(maybe, field(text))).toEqual([])
    expect(output(field(text), maybe)).toEqual(['create_page: output.field may now be null'])
    expect(output(field(text), object({ field: text }, []))).toEqual(['create_page: output.field may now be missing'])
  })

  test('a value taken off a list breaks, so a renamed one does', () => {
    const roles = (...values: string[]) => field({ oneOf: values.map(value => ({ const: value, type: 'string' })) })
    expect(input(roles('read', 'write'), roles('read', 'edit'))).toEqual(['create_page: input.field no longer takes "write"'])
    expect(output(roles('read', 'write'), roles('read', 'edit'))).toEqual(['create_page: output.field no longer gives "write"'])
  })

  test('a narrower range of numbers breaks an input, a wider one an output', () => {
    const [small, large] = [field({ type: 'integer', format: 'uint8' } as Schema), field({ type: 'integer', format: 'uint32' } as Schema)]
    expect(input(small, large)).toEqual([])
    expect(output(large, small)).toEqual([])
    expect(input(large, small)).toEqual(['create_page: input.field no longer takes an integer from 0 to 4294967295'])
    expect(output(small, large)).toEqual(['create_page: output.field may now be an integer from 0 to 4294967295'])
  })

  test('a value of a list that a range of numbers does not hold breaks', () => {
    const byte = field({ type: 'integer', format: 'uint8' } as Schema)
    expect(input(field({ enum: [300] }), byte)).toEqual(['create_page: input.field no longer takes 300'])
    expect(input(field({ enum: [1.5] }), byte)).toEqual(['create_page: input.field no longer takes 1.5'])
    expect(input(field({ enum: [200] }), byte)).toEqual([])
    expect(output(field({ enum: [-1] }), field({ type: 'integer', format: 'uint32' } as Schema))).toEqual([
      'create_page: output.field no longer gives -1',
      'create_page: output.field may now be an integer from 0 to 4294967295',
    ])
  })

  test('a map that takes less breaks an input', () => {
    const map = (values?: Schema) => field({ type: 'object', ...(values && { additionalProperties: values }) })
    expect(input(map(), map(text))).toEqual(['create_page: input.field.* no longer takes any value'])
    expect(input(map(text), map())).toEqual([])
    expect(output(map(), map(text))).toEqual([])
  })

  test('another default changes what leaving an input out means', () => {
    const comments = (value: boolean) => object({ comments: { type: 'boolean', default: value } as Schema }, [])
    expect(input(comments(false), comments(true))).toEqual(['create_page: input.comments, when left out, is now true and was false'])
  })

  test('one of several tagged objects may be added, but not removed, and its fields are named', () => {
    const member = object({ kind: { type: 'string', const: 'member' }, member_id: text })
    const agent = object({ kind: { type: 'string', const: 'agent' }, agent_id: text })
    const group = object({ kind: { type: 'string', const: 'group' }, group_id: text })
    const holder = (...of: Schema[]) => field({ oneOf: of })
    expect(input(holder(member, agent), holder(group, agent, member))).toEqual([])
    expect(output(holder(member, agent), holder(group, agent, member))).toEqual([])
    expect(output(holder(member, agent, group), holder(member, agent))).toEqual(['create_page: output.field no longer gives an object with kind "group"'])
    const renamed = object({ kind: { type: 'string', const: 'agent' }, id: text })
    expect(output(holder(member, agent), holder(member, renamed))).toEqual(['create_page: output.field(agent).agent_id is gone'])
  })

  test('an object without a tag added to several breaks an output, since a client cannot tell it apart', () => {
    const [a, b, c] = ['a', 'b', 'c'].map(name => object({ [name]: text }))
    expect(output(field({ anyOf: [a, b] }), field({ anyOf: [a, b, c] }))).toEqual(['create_page: output.field may now be an object'])
    const member = object({ kind: { type: 'string', const: 'member' }, member_id: text })
    const agent = object({ kind: { type: 'string', const: 'agent' }, agent_id: text })
    expect(output(field({ oneOf: [member, agent] }), field({ oneOf: [member, agent, c] }))).toEqual(['create_page: output.field may now be an object'])
  })

  test('a field of any value, beside a tag, is compared like the rest', () => {
    const data = (kind: string) => object({ kind: { type: 'string', const: kind }, data: true as unknown as Schema })
    const holder = field({ oneOf: [data('a'), data('b')] })
    expect(output(holder, holder)).toEqual([])
    expect(input(holder, holder)).toEqual([])
  })

  test('a type that contains itself is compared once', () => {
    const entry = (name: string): Schema => ({ ...object({ [name]: text, children: { type: 'array', items: { $ref: '#' } } }) })
    expect(output(entry('title'), entry('title'))).toEqual([])
    expect(output(entry('title'), entry('name'))).toEqual(['create_page: output.title is gone'])
  })

  test('a type that contains itself is compared once, also when it may be null or is a list', () => {
    const node = (name: string): Schema => ({
      $ref: '#/$defs/Node',
      $defs: { Node: { type: ['object', 'null'], properties: { [name]: text, children: { type: 'array', items: { $ref: '#/$defs/Node' } } } } },
    })
    expect(output(node('title'), node('title'))).toEqual([])
    expect(output(node('title'), node('name'))).toEqual(['create_page: output.title is gone'])
    const tree: Schema = { $ref: '#/$defs/Tree', $defs: { Tree: { type: 'array', items: { $ref: '#/$defs/Tree' } } } }
    expect(input(tree, structuredClone(tree))).toEqual([])
  })

  test('a schema the check does not understand stops it', () => {
    const pattern = field({ type: 'string', pattern: '^a' } as Schema)
    expect(() => input(pattern, pattern)).toThrow(/uses "pattern"/)
  })
})

test('an operation that Agents or read-only Tokens could call and no longer can breaks', () => {
  expect(breakingChanges([createPage], [{ ...createPage, browser_only: true }])[0]).toMatch(/^create_page: is now browser-only/)
  expect(breakingChanges([listTags], [{ ...listTags, changes: true }])[0]).toMatch(/^list_tags: now counts as changing something/)
})

describe('accepting', () => {
  const last = (release: string): Snapshot => ({ release, operations: [createPage, listTags] })
  const gone = 'list_tags: the operation is gone'

  test('a breaking change is told until it is accepted, and an acceptance goes with what it accepted', () => {
    expect(problems(last('0.10.0'), [], '0.10.0', [createPage])[0]).toContain(`  - ${gone}\n`)
    expect(problems(last('0.10.0'), [{ reason: 'Merged into search.', changes: [gone] }], '0.10.0', [createPage])).toEqual([])
    expect(problems(last('0.10.0'), [{ reason: 'Merged into search.', changes: [gone] }], '0.10.0', [createPage, listTags])[0]).toContain('Remove:')
  })

  test('a bumped version asks for its own operations, and a pre-release for none', () => {
    expect(problems(last('0.10.0'), [], '0.11.0', [createPage, listTags])[0]).toContain('compatibility -- release')
    expect(problems(last('1.0.0'), [], '1.1.0-rc.1', [createPage, listTags])).toEqual([])
  })

  test('the operations of a Release are kept once, so an acceptance is not lost without a bump', () => {
    expect(refusal(last('0.10.0'), [{ reason: 'Merged into search.', changes: [gone] }], '0.10.0')).toContain('bump the version first')
    expect(refusal(last('1.1.0'), [], '1.1.0')).toContain('from the commit before the bump')
  })

  test('from 1.0 on only a major Release holds breaking changes, or one that closes a security hole', () => {
    const accepted = [{ reason: 'Merged into search.', changes: [gone] }]
    expect(refusal(last('0.10.0'), accepted, '0.11.0')).toBeUndefined()
    expect(refusal(last('0.10.0'), accepted, '1.0.0')).toBeUndefined()
    expect(refusal(last('1.0.0'), accepted, '1.1.0')).toContain('only 2.0.0 can')
    expect(refusal(last('1.4.0'), accepted, '2.0.0')).toBeUndefined()
    expect(refusal(last('1.0.0'), [{ ...accepted[0], security: true }], '1.0.1')).toBeUndefined()
  })
})

describe('the operations of the last Release', () => {
  const file = readFileSync(fileURLToPath(new URL('../../server/compatibility/operations.json', import.meta.url)), 'utf8')
  const last: Snapshot = JSON.parse(file)

  test('are kept as the check writes them', () => {
    expect(written(last)).toBe(file)
  })

  test('notice a real operation removed, a field renamed and an input required', () => {
    const now = structuredClone(last.operations).filter(operation => operation.name !== 'list_tags')
    const getPage = now.find(operation => operation.name === 'get_page')!
    getPage.output.properties!.heading = getPage.output.properties!.title
    delete getPage.output.properties!.title
    now.find(operation => operation.name === 'create_page')!.input.required!.push('parent_id')

    expect(breakingChanges(last.operations, now).sort()).toEqual([
      'create_page: input.parent_id is now required',
      'get_page: output.title is gone',
      'list_tags: the operation is gone',
    ])
  })
})
