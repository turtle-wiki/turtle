/*
 * Fills in a text of a catalogue. Texts are written in the part of ICU
 * MessageFormat that Weblate and other translation tools understand:
 * `{name}` for a value, `{count, plural, one {# Page} other {# Pages}}` for
 * a number's plural forms, with `=0` and the like for an exact number, and
 * `{kind, select, folder {…} other {…}}` for a choice by a word. A number in
 * a value or a `#` is written as the language writes numbers. An apostrophe
 * is an apostrophe, unless it stands right before a brace: then it quotes
 * up to the next apostrophe, so `'{'` is a brace.
 */

export type Values = Record<string, string | number>

type Part =
  | { kind: 'text'; text: string }
  | { kind: 'value'; name: string }
  | { kind: 'pound' }
  | { kind: 'plural'; name: string; cases: Map<string, Part[]> }
  | { kind: 'select'; name: string; cases: Map<string, Part[]> }

const parsed = new Map<string, Part[]>()

/** The text with its values filled in, written for the given language, such as "de". */
export function formatMessage(message: string, values: Values, language: string): string {
  let parts = parsed.get(message)
  if (!parts) {
    parts = parse(message)
    parsed.set(message, parts)
  }
  return render(parts, values, language, null)
}

/** The names of the values a text uses, such as `count` and `name`; it throws on a text that is not well formed. */
export function placeholders(message: string): Set<string> {
  const names = new Set<string>()
  const collect = (parts: Part[]) => {
    for (const part of parts) {
      if (part.kind === 'value') names.add(part.name)
      if (part.kind === 'plural' || part.kind === 'select') {
        names.add(part.name)
        for (const inner of part.cases.values()) collect(inner)
      }
    }
  }
  collect(parse(message))
  return names
}

function render(parts: Part[], values: Values, language: string, count: number | null): string {
  let out = ''
  for (const part of parts) {
    switch (part.kind) {
      case 'text':
        out += part.text
        break
      case 'pound':
        out += count === null ? '#' : number(count, language)
        break
      case 'value': {
        const value = values[part.name]
        out += value === undefined ? `{${part.name}}` : typeof value === 'number' ? number(value, language) : value
        break
      }
      case 'plural': {
        const n = Number(values[part.name] ?? 0)
        const chosen =
          part.cases.get(`=${n}`) ?? part.cases.get(plurals(language).select(n)) ?? part.cases.get('other') ?? []
        out += render(chosen, values, language, n)
        break
      }
      case 'select': {
        const chosen = part.cases.get(String(values[part.name])) ?? part.cases.get('other') ?? []
        out += render(chosen, values, language, count)
        break
      }
    }
  }
  return out
}

const pluralRules = new Map<string, Intl.PluralRules>()
function plurals(language: string): Intl.PluralRules {
  let rules = pluralRules.get(language)
  if (!rules) pluralRules.set(language, (rules = new Intl.PluralRules(language)))
  return rules
}

const numberFormats = new Map<string, Intl.NumberFormat>()
function number(value: number, language: string): string {
  let format = numberFormats.get(language)
  if (!format) numberFormats.set(language, (format = new Intl.NumberFormat(language)))
  return format.format(value)
}

function parse(message: string): Part[] {
  let at = 0

  function fail(why: string): never {
    throw new Error(`${why} at ${at} in "${message}"`)
  }

  function name(): string {
    const match = /^\s*([A-Za-z_][\w]*)\s*/.exec(message.slice(at))
    if (!match) fail('expected a name')
    at += match[0].length
    return match[1]
  }

  /** Parts up to the closing brace of the case, or the end at the top. */
  function parts(inPlural: boolean, top: boolean): Part[] {
    const out: Part[] = []
    let text = ''
    const flush = () => {
      if (text) out.push({ kind: 'text', text })
      text = ''
    }
    while (at < message.length) {
      const char = message[at]
      if (char === "'" && message[at + 1] === "'") {
        text += "'"
        at += 2
      } else if (char === "'" && (message[at + 1] === '{' || message[at + 1] === '}' || (inPlural && message[at + 1] === '#'))) {
        const end = message.indexOf("'", at + 1)
        if (end < 0) fail('unclosed quote')
        text += message.slice(at + 1, end)
        at = end + 1
      } else if (char === '{') {
        flush()
        at++
        out.push(argument())
      } else if (char === '}') {
        if (top) fail('unexpected }')
        flush()
        return out
      } else if (char === '#' && inPlural) {
        flush()
        out.push({ kind: 'pound' })
        at++
      } else {
        text += char
        at++
      }
    }
    if (!top) fail('unclosed {')
    flush()
    return out
  }

  function argument(): Part {
    const argName = name()
    if (message[at] === '}') {
      at++
      return { kind: 'value', name: argName }
    }
    if (message[at] !== ',') fail('expected , or }')
    at++
    const type = name()
    if (type !== 'plural' && type !== 'select') fail(`unknown type ${type}`)
    if (message[at] !== ',') fail('expected ,')
    at++
    const cases = new Map<string, Part[]>()
    for (;;) {
      const match = /^\s*(=\d+|[A-Za-z_][\w-]*)\s*/.exec(message.slice(at))
      if (!match) break
      at += match[0].length
      if (message[at] !== '{') fail('expected {')
      at++
      cases.set(match[1], parts(type === 'plural', false))
      at++ // the closing brace
    }
    while (message[at] === ' ') at++
    if (message[at] !== '}') fail('expected }')
    at++
    if (!cases.has('other')) fail(`${type} without other`)
    return { kind: type, name: argName, cases }
  }

  return parts(false, true)
}
