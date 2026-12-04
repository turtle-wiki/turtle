/*
 * Placeholders: marks in a Template's content that are filled in when a Page
 * is made from it, written `:placeholder[Today's date]{fill=date}` and
 * `:placeholder[Your name]{fill=creator}` (ADR-0013). The editor keeps one as
 * the directive it is written as, and the server fills it in
 * (`server/src/ops/templates.rs`).
 */

/** What a placeholder is filled in with: today's date, or the name of whoever creates the Page. */
export const FILLS = ['date', 'creator'] as const
export type Fill = (typeof FILLS)[number]

/**
 * The placeholder a directive's source is, if it is one: its label, with its
 * escapes read, and what fills it in. `fill` is null for one this Turtle does
 * not know, which is never filled in.
 */
export function placeholderOf(source: string): { label: string; fill: Fill | null } | null {
  const NAME = ':placeholder'
  if (!source.startsWith(NAME)) return null
  let at = NAME.length
  let label = ''
  if (source[at] === '[') {
    const read = labelAt(source, at)
    if (!read) return null
    ;[label, at] = read
  }
  let attributes: [string, string][] = []
  if (source[at] === '{') {
    const read = attributesAt(source, at)
    if (!read) return null
    ;[attributes, at] = read
  }
  if (at === NAME.length || at !== source.length) return null
  const fill = attributes.find(([key]) => key === 'fill')?.[1]
  return { label, fill: FILLS.find(known => known === fill) ?? null }
}

/* Read as the server reads a directive (`server/src/directive.rs`), so that
   the editor shows as a placeholder exactly what the server fills in. */

/** The label between brackets at `at`, which may hold balanced brackets and escapes, and where it ends. */
function labelAt(source: string, at: number): [string, number] | null {
  let depth = 0
  let out = ''
  for (let i = at + 1; i < source.length; i++) {
    const c = source[i]
    if (c === '\n' || c === '\r') return null
    if (c === '\\') {
      const escaped = source[++i]
      if (escaped === undefined || escaped === '\n' || escaped === '\r') return null
      out += /[!-/:-@[-`{-~]/.test(escaped) ? escaped : `\\${escaped}`
    } else if (c === ']' && depth === 0) {
      return [out, i + 1]
    } else {
      if (c === '[') depth++
      if (c === ']') depth--
      out += c
    }
  }
  return null
}

/** The attributes between braces at `at`: `key=value`, `key="value"`, `key='value'` or a bare `key`, and where they end. */
function attributesAt(source: string, at: number): [[string, string][], number] | null {
  const out: [string, string][] = []
  const attribute = /[ \t]*(?:(\})|([A-Za-z_][\w.:-]*)(?:=(?:"([^"\n\r]*)"|'([^'\n\r]*)'|([^\s"'=<>`{}]+)))?(?=[ \t}]))/y
  attribute.lastIndex = at + 1
  for (;;) {
    const read = attribute.exec(source)
    if (!read) return null
    if (read[1]) return [out, attribute.lastIndex]
    out.push([read[2], read[3] ?? read[4] ?? read[5] ?? ''])
  }
}

/** A placeholder as it is written, its label on one line and without a `|`, which would end a table cell. */
export function placeholderSource(label: string, fill: Fill): string {
  const kept = label.replace(/\r\n|[\r\n]/g, ' ').replace(/\|/g, '/').replace(/[\\[\]]/g, '\\$&')
  return `:placeholder[${kept}]{fill=${fill}}`
}
