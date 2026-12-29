// Finds breaking changes to the operations, and with them to the HTTP API and
// the MCP tools (ADR-0022, docs/compatibility.md): it compares the catalogue,
// as `turtle catalogue` prints it, with the operations of the last Release,
// kept in server/compatibility/operations.json.
//
//   npm --prefix web run compatibility                       compares; scripts/check.sh runs it
//   npm --prefix web run compatibility -- accept "<reason>"  accepts what breaks, in breaking-changes.json
//   npm --prefix web run compatibility -- release            keeps today's operations as the last Release's
//
// It sees names, types and what is required, not what an operation does.

import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { readCatalogue, type Operation, type Schema } from './generate-operations.ts'

/** An operation as the snapshot keeps it: without its descriptions, which may change. */
export type KeptOperation = Omit<Operation, 'description'>
export type Snapshot = { release: string; operations: KeptOperation[] }
/** Breaking changes someone meant, each as the check words it. */
export type Accepted = { reason: string; security?: boolean; changes: string[] }

type Direction = 'input' | 'output'

/** One form a value may take. A schema with alternatives is a list of them. */
type Shape =
  | { is: 'any' }
  | { is: 'null' | 'string' | 'boolean' }
  | { is: 'number'; integer: boolean; low: number; high: number }
  | { is: 'value'; value: unknown }
  | { is: 'object'; schema: Schema; root: Schema }
  | { is: 'array'; items: Schema | boolean; root: Schema }

type ObjectShape = Extract<Shape, { is: 'object' }>
type ArrayShape = Extract<Shape, { is: 'array' }>

/** What the comparison understands. Another keyword stops it, so that nothing is passed over in silence. */
const KEYWORDS = new Set([
  '$schema', '$defs', '$ref', 'title', 'description', 'deprecated', 'default', 'type', 'format', 'minimum', 'maximum',
  'const', 'enum', 'anyOf', 'oneOf', 'properties', 'required', 'additionalProperties', 'items',
])

const RANGES: Record<string, [number, number]> = {
  uint8: [0, 2 ** 8 - 1],
  uint16: [0, 2 ** 16 - 1],
  uint32: [0, 2 ** 32 - 1],
  uint64: [0, 2 ** 64 - 1],
  uint: [0, 2 ** 64 - 1],
  int8: [-(2 ** 7), 2 ** 7 - 1],
  int16: [-(2 ** 15), 2 ** 15 - 1],
  int32: [-(2 ** 31), 2 ** 31 - 1],
  int64: [-(2 ** 63), 2 ** 63 - 1],
  int: [-(2 ** 63), 2 ** 63 - 1],
  float: [-Infinity, Infinity],
  double: [-Infinity, Infinity],
}

type Numeric = Schema & { format?: string; minimum?: number; maximum?: number; default?: unknown }

// A schema of several types is split into one per type, and the same one each
// time, so that a type that contains itself is recognised when it comes round again.
const split = new WeakMap<Schema, Map<string, Schema>>()
function single(schema: Schema, type: string): Schema {
  const byType = split.get(schema) ?? new Map<string, Schema>()
  split.set(schema, byType)
  if (!byType.has(type)) byType.set(type, { ...schema, type })
  return byType.get(type)!
}

/** The forms a value of this schema may take, references followed. */
function shapes(schema: Schema | boolean, root: Schema): Shape[] {
  if (schema === true) return [{ is: 'any' }]
  if (schema === false) return []
  const unknown = Object.keys(schema).find(keyword => !KEYWORDS.has(keyword))
  if (unknown) {
    throw new Error(`A schema in the catalogue uses "${unknown}", which web/scripts/compatibility.ts cannot compare yet. Teach it there.`)
  }
  if (schema.$ref) {
    const target = schema.$ref === '#' ? root : root.$defs?.[schema.$ref.replace(/^#\/\$defs\//, '')]
    if (!target) throw new Error(`The reference ${schema.$ref} in the catalogue leads nowhere.`)
    return shapes(target, root)
  }
  const alternatives = schema.anyOf ?? schema.oneOf
  if (alternatives) return alternatives.flatMap(part => shapes(part, root))
  if ('const' in schema) return [{ is: 'value', value: schema.const }]
  if (schema.enum) return schema.enum.map(value => ({ is: 'value', value }))
  if (Array.isArray(schema.type)) return schema.type.flatMap(type => shapes(single(schema, type), root))
  switch (schema.type) {
    case undefined:
      return [{ is: 'any' }]
    case 'null':
    case 'string':
    case 'boolean':
      return [{ is: schema.type }]
    case 'integer':
    case 'number': {
      const { format, minimum, maximum } = schema as Numeric
      const range = format === undefined ? [-Infinity, Infinity] : RANGES[format]
      if (!range) throw new Error(`A number in the catalogue has the format "${format}", which web/scripts/compatibility.ts does not know.`)
      return [{
        is: 'number',
        integer: schema.type === 'integer',
        low: Math.max(range[0], minimum ?? -Infinity),
        high: Math.min(range[1], maximum ?? Infinity),
      }]
    }
    case 'object':
      return [{ is: 'object', schema, root }]
    case 'array':
      return [{ is: 'array', items: schema.items ?? true, root }]
    default:
      throw new Error(`A schema in the catalogue has the type "${schema.type}", which web/scripts/compatibility.ts does not know.`)
  }
}

/** Whether every value of the simple form `narrow` is also one of `wide`. */
function fits(narrow: Shape, wide: Shape): boolean {
  if (wide.is === 'any') return true
  if (narrow.is === 'value') {
    const { value } = narrow
    if (wide.is === 'value') return value === wide.value
    if (wide.is === 'number') {
      return typeof value === 'number' && (!wide.integer || Number.isInteger(value)) && value >= wide.low && value <= wide.high
    }
    if (value === null) return wide.is === 'null'
    if (Array.isArray(value)) return wide.is === 'array'
    return wide.is === typeof value
  }
  if (narrow.is === 'number' && wide.is === 'number') {
    return (narrow.integer || !wide.integer) && narrow.low >= wide.low && narrow.high <= wide.high
  }
  return narrow.is === wide.is
}

function named(shape: Shape): string {
  switch (shape.is) {
    case 'any':
      return 'any value'
    case 'null':
      return 'null'
    case 'value':
      return JSON.stringify(shape.value)
    case 'number': {
      const kind = shape.integer ? 'an integer' : 'a number'
      return Number.isFinite(shape.low) || Number.isFinite(shape.high) ? `${kind} from ${shape.low} to ${shape.high}` : kind
    }
    case 'object': {
      const tags = tagsOf(shape)
      if (tags.length === 0) return 'an object'
      return `an object with ${tags.map(([name, value]) => `${name} ${JSON.stringify(value)}`).join(', ')}`
    }
    default:
      return `${shape.is === 'array' ? 'an' : 'a'} ${shape.is}`
  }
}

/** The fields with one fixed value that tell an object from its alternatives, such as `kind`. */
function tagsOf(shape: ObjectShape): [string, unknown][] {
  // A field of any value, such as a serde_json::Value, has the schema `true`.
  const properties: Record<string, Schema | boolean> = shape.schema.properties ?? {}
  return Object.entries(properties).flatMap(([name, property]) =>
    typeof property === 'object' && 'const' in property ? [[name, property.const] as [string, unknown]] : [],
  )
}

/** Compares one operation's input or output, collecting what breaks. */
class Comparison {
  // Types that contain themselves, such as a tree's Entries, are compared once on each way down.
  private readonly under: [Schema | boolean, Schema | boolean][] = []
  private readonly direction: Direction

  constructor(direction: Direction) {
    this.direction = direction
  }

  schemas(before: Schema | boolean, beforeRoot: Schema, after: Schema | boolean, afterRoot: Schema, place: string): string[] {
    return this.direction === 'input'
      ? this.taken(shapes(before, beforeRoot), shapes(after, afterRoot), place)
      : this.given(shapes(before, beforeRoot), shapes(after, afterRoot), place)
  }

  /** An input still takes everything it took. */
  private taken(before: Shape[], after: Shape[], place: string): string[] {
    return before.flatMap(shape => {
      if (after.some(other => other.is === 'any')) return []
      const compared = this.withPartner(shape, before, after, place)
      if (compared) return compared
      return after.some(other => fits(shape, other)) && !isNested(shape) ? [] : [`${place} no longer takes ${named(shape)}`]
    })
  }

  /**
   * An output gives nothing of a form it never gave. A list of values or of
   * tagged objects may grow, since clients pass over what they do not know,
   * but it does not lose any: that is how a renamed value shows.
   */
  private given(before: Shape[], after: Shape[], place: string): string[] {
    if (before.some(shape => shape.is === 'any')) return []
    const lost = before.flatMap(shape => {
      const compared = this.withPartner(shape, before, after, place)
      if (compared) return compared
      const mayGo = !isNested(shape) && (shape.is !== 'value' || after.some(other => fits(shape, other)))
      return mayGo ? [] : [`${place} no longer gives ${named(shape)}`]
    })
    // Only objects that each carry a tag, such as `kind`, can be told apart by
    // a client, and so passed over when the tag is one it does not know.
    const objects = before.filter(shape => shape.is === 'object')
    const tags = new Set(objects.flatMap(shape => tagsOf(shape).map(([name]) => name)))
    const tagged = objects.length > 1 && objects.every(shape => tagsOf(shape).length > 0)
    const gained = after.flatMap(shape => {
      const known =
        shape.is === 'object'
          ? objects.length > 0 &&
            ((tagged && tagsOf(shape).some(([name]) => tags.has(name))) || count(after, 'object') <= objects.length)
          : shape.is === 'array'
            ? before.some(other => other.is === 'array')
            : before.some(other => fits(shape, other)) ||
              (shape.is === 'value' && before.some(other => other.is === 'value' && typeof other.value === typeof shape.value))
      return known ? [] : [`${place} may now be ${named(shape)}`]
    })
    return [...lost, ...new Set(gained)]
  }

  /** What breaks between an object or array and the one it has become, if there is one. */
  private withPartner(shape: Shape, before: Shape[], after: Shape[], place: string): string[] | undefined {
    if (shape.is === 'array') {
      const outcomes = after.flatMap(other => (other.is === 'array' ? [this.arrays(shape, other, `${place}[]`)] : []))
      return fewest(outcomes)
    }
    if (shape.is !== 'object') return undefined
    const others = after.filter(other => other.is === 'object')
    const tags = tagsOf(shape)
    const alone = count(before, 'object') === 1 && others.length === 1
    const candidates = alone || tags.length === 0
      ? others
      : others.filter(other => tagsOf(other).some(([name, value]) => tags.some(([tag, was]) => tag === name && was === value)))
    // Which of several tagged objects something is about is part of its place.
    const within = alone || tags.length === 0 ? place : `${place}(${tags.map(([, value]) => value).join(', ')})`
    return fewest(candidates.map(other => this.objects(shape, other, within)))
  }

  private arrays(before: ArrayShape, after: ArrayShape, place: string): string[] {
    if (this.isUnder(before.items, after.items)) return []
    this.under.push([before.items, after.items])
    const changes = this.schemas(before.items, before.root, after.items, after.root, place)
    this.under.pop()
    return changes
  }

  private isUnder(before: Schema | boolean, after: Schema | boolean): boolean {
    return typeof before === 'object' && this.under.some(([was, is]) => was === before && is === after)
  }

  private objects(before: ObjectShape, after: ObjectShape, place: string): string[] {
    if (this.isUnder(before.schema, after.schema)) return []
    this.under.push([before.schema, after.schema])
    const was = before.schema.properties ?? {}
    const is = after.schema.properties ?? {}
    const required = (shape: ObjectShape, name: string) => shape.schema.required?.includes(name) ?? false
    const changes: string[] = []
    for (const [name, property] of Object.entries(was)) {
      const field = `${place}.${name}`
      if (!(name in is)) {
        changes.push(`${field} is gone`)
        continue
      }
      changes.push(...this.schemas(property, before.root, is[name], after.root, field))
      if (this.direction === 'output') {
        if (required(before, name) && !required(after, name)) changes.push(`${field} may now be missing`)
      } else if (!required(before, name)) {
        const [meant, means] = [property, is[name]].map(schema => JSON.stringify((schema as Numeric).default ?? null))
        if (required(after, name)) changes.push(`${field} is now required`)
        else if (meant !== means) changes.push(`${field}, when left out, is now ${means} and was ${meant}`)
      }
    }
    if (this.direction === 'input') {
      for (const name of Object.keys(is)) {
        if (!(name in was) && required(after, name)) changes.push(`${place}.${name} is new and required`)
      }
      if (before.schema.additionalProperties !== false && after.schema.additionalProperties === false) {
        changes.push(`${place} now refuses fields it does not know`)
      }
    }
    // Fields beyond the named ones: any value when nothing is said.
    const [mapped, maps] = [before.schema.additionalProperties ?? true, after.schema.additionalProperties ?? true]
    const narrowed = this.direction === 'input' && typeof maps === 'object'
    if (typeof mapped === 'object' || narrowed) changes.push(...this.schemas(mapped, before.root, maps, after.root, `${place}.*`))
    this.under.pop()
    return changes
  }
}

const isNested = (shape: Shape) => shape.is === 'object' || shape.is === 'array'
const count = (of: Shape[], is: Shape['is']) => of.filter(shape => shape.is === is).length
/** The outcome with the least that breaks: the alternative something most likely became. */
const fewest = (outcomes: string[][]): string[] | undefined => outcomes.sort((a, b) => a.length - b.length)[0]

/** Everything in `after` that breaks a client written for `before`, each naming the operation and the field. */
export function breakingChanges(before: KeptOperation[], after: KeptOperation[]): string[] {
  const now = new Map(after.map(operation => [operation.name, operation]))
  return before.flatMap(was => {
    const is = now.get(was.name)
    if (!is) return [`${was.name}: the operation is gone`]
    const changes = (['input', 'output'] as const).flatMap(direction =>
      new Comparison(direction).schemas(was[direction], was[direction], is[direction], is[direction], direction),
    )
    if (!was.browser_only && is.browser_only) changes.push('is now browser-only, so it has no MCP tool and no Token can call it')
    if (!was.changes && is.changes) changes.push('now counts as changing something, so a read-only Token cannot call it')
    return changes.map(change => `${was.name}: ${change}`)
  })
}

/** Below 1.0 nothing is promised yet. */
const promised = (release: string) => Number(release.split('.')[0]) >= 1
const major = (release: string) => release.split('.')[0]

/** Why the operations as they are now do not pass, or none. */
export function problems(last: Snapshot, accepted: Accepted[], version: string, now: KeptOperation[]): string[] {
  // A pre-release such as 2.0.0-rc.1 is compared with the last full Release.
  if (last.release !== version && !version.includes('-')) {
    return [
      `server/compatibility/operations.json holds the operations of ${last.release}, and this is ${version}. ` +
        'Once the version is bumped for a Release, run: npm --prefix web run compatibility -- release',
    ]
  }
  const { breaking, stale } = sorted(last, accepted, now)
  const found: string[] = []
  if (breaking.length > 0) {
    const allowed = promised(last.release)
      ? `Within ${major(last.release)}.x an operation is added to, never broken (docs/compatibility.md). Keep the old form beside the new one. Only what is meant for the next major Release, or closes a security hole that cannot be closed otherwise, is accepted:`
      : 'Before 1.0 that is allowed, but not by accident. If it is not meant, keep the old form. If it is, accept it, and the maintainer decides on it in the pull request (docs/agents/decisions.md):'
    found.push(
      `This breaks clients of ${last.release}:\n${breaking.map(change => `  - ${change}`).join('\n')}\n\n${allowed}\n` +
        '  npm --prefix web run compatibility -- accept "<why it has to break>"',
    )
  }
  if (stale.length > 0) {
    found.push(
      `server/compatibility/breaking-changes.json accepts what does not break, or no longer does. Remove:\n${stale.map(change => `  - ${change}`).join('\n')}`,
    )
  }
  return found
}

/** What breaks and is not accepted, and what is accepted and does not break. */
function sorted(last: Snapshot, accepted: Accepted[], now: KeptOperation[]) {
  const changes = breakingChanges(last.operations, now)
  const known = accepted.flatMap(entry => entry.changes)
  return {
    breaking: changes.filter(change => !known.includes(change)),
    stale: known.filter(change => !changes.includes(change)),
  }
}

/** Why `version` cannot become a Release with the breaking changes accepted for it, or none. */
export function refusal(last: Snapshot, accepted: Accepted[], version: string): string | undefined {
  if (version.includes('-')) return `${version} is a pre-release. Operations are compared with the last full Release, so there is nothing to keep.`
  // Comparing with itself would lose what was accepted, and hold what is new in this Release as if clients had it.
  if (last.release === version) {
    return (
      `server/compatibility/operations.json holds the operations of ${version} already. For the next Release, bump the version first. ` +
      `If an operation changed after the bump to ${version}, restore server/compatibility from the commit before the bump, and run this again.`
    )
  }
  const broken = accepted.filter(entry => !entry.security).flatMap(entry => entry.changes)
  if (promised(last.release) && major(version) === major(last.release) && broken.length > 0) {
    return `${version} cannot break clients of ${last.release}; only ${Number(major(last.release)) + 1}.0.0 can:\n${broken.map(change => `  - ${change}`).join('\n')}`
  }
}

function withoutDescriptions<T>(schema: T): T {
  // `properties` and `$defs` hold names, and a field may be called "description".
  const strip = (value: unknown, names: boolean): unknown => {
    if (Array.isArray(value)) return value.map(item => strip(item, false))
    if (value === null || typeof value !== 'object') return value
    return Object.fromEntries(
      Object.entries(value)
        .filter(([key]) => names || !['$schema', 'title', 'description'].includes(key))
        .map(([key, item]) => [key, key === 'default' && !names ? item : strip(item, !names && (key === 'properties' || key === '$defs'))]),
    )
  }
  return strip(schema, false) as T
}

/** The operations of a catalogue as the snapshot keeps them. */
export function kept(operations: Operation[]): KeptOperation[] {
  return operations
    .map(({ name, browser_only, changes, input, output }) => ({
      name, browser_only, changes, input: withoutDescriptions(input), output: withoutDescriptions(output),
    }))
    .sort((a, b) => (a.name < b.name ? -1 : 1))
}

/** The snapshot as a file: a line for each operation, so a diff shows which ones changed. */
export function written({ release, operations }: Snapshot): string {
  return `{\n"release": ${JSON.stringify(release)},\n"operations": [\n${operations.map(operation => JSON.stringify(operation)).join(',\n')}\n]\n}\n`
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const at = (path: string) => fileURLToPath(new URL(`../../server/${path}`, import.meta.url))
  const operationsFile = at('compatibility/operations.json')
  const acceptedFile = at('compatibility/breaking-changes.json')
  const last: Snapshot = JSON.parse(readFileSync(operationsFile, 'utf8'))
  const accepted: Accepted[] = JSON.parse(readFileSync(acceptedFile, 'utf8'))
  const version = /^version = "(.*)"$/m.exec(readFileSync(at('Cargo.toml'), 'utf8'))![1]
  const now = kept(readCatalogue())
  const accept = (entries: Accepted[]) => writeFileSync(acceptedFile, `${JSON.stringify(entries, null, 2)}\n`)
  const fail = (message: string): never => {
    console.error(message)
    process.exit(1)
  }

  const [command, reason] = process.argv.slice(2)
  if (command === undefined) {
    const found = problems(last, accepted, version, now)
    if (found.length > 0) fail(found.join('\n\n'))
  } else if (command === 'accept') {
    if (!reason?.trim()) fail('Say why it has to break: npm --prefix web run compatibility -- accept "<reason>"')
    const { breaking } = sorted(last, accepted, now)
    if (breaking.length === 0) fail('Nothing breaks that is not accepted already.')
    accept([...accepted, { reason: reason.trim(), changes: breaking }])
    console.log(`Accepted in server/compatibility/breaking-changes.json:\n${breaking.map(change => `  - ${change}`).join('\n')}`)
  } else if (command === 'release') {
    const refused = refusal(last, accepted, version)
    if (refused) fail(refused)
    const { breaking, stale } = sorted(last, accepted, now)
    if (breaking.length + stale.length > 0) fail(problems({ ...last, release: version }, accepted, version, now).join('\n\n'))
    if (accepted.length > 0) {
      console.log('Name these breaking changes in the release notes:')
      for (const entry of accepted) console.log(`${entry.reason}\n${entry.changes.map(change => `  - ${change}`).join('\n')}`)
    }
    writeFileSync(operationsFile, written({ release: version, operations: now }))
    accept([])
    console.log(`server/compatibility/operations.json now holds the operations of ${version}.`)
  } else {
    fail(`There is no "${command}". Use accept or release, or neither to compare.`)
  }
}
