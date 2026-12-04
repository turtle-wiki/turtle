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
  const written = /^:placeholder(?:\[((?:\\.|[^\\\]\n])*)\])?(?:\{([^}\n]*)\})?$/.exec(source)
  if (!written || (written[1] === undefined && written[2] === undefined)) return null
  const named = /(?:^|\s)fill=(?:"([^"]*)"|([^\s"]+))/.exec(written[2] ?? '')
  const fill = named?.[1] ?? named?.[2]
  return {
    label: (written[1] ?? '').replace(/\\(.)/g, '$1'),
    fill: FILLS.find(known => known === fill) ?? null,
  }
}

/** A placeholder as it is written, its label on one line and without a `|`, which would end a table cell. */
export function placeholderSource(label: string, fill: Fill): string {
  const kept = label.replace(/\r\n|[\r\n]/g, ' ').replace(/\|/g, '/').replace(/[\\[\]]/g, '\\$&')
  return `:placeholder[${kept}]{fill=${fill}}`
}
