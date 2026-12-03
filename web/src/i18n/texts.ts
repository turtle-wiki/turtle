/*
 * Finds texts for people written into a component or module rather than
 * taken from the catalogue, as far as a tool can tell: words between tags,
 * the attributes that hold words (`title`, `aria-label`, `placeholder` and
 * the like), and in code, strings that read like a sentence or a label: a
 * capital letter, then words with spaces between them. Used by the check in
 * catalogues.test.ts.
 */

/** Words that stay as they are in every language. */
const NAMES = new Set(['Turtle'])

/** Attributes and props whose value is read by a person. */
const TEXT_ATTRIBUTES = new Set([
  'alt',
  'aria-description',
  'aria-label',
  'aria-roledescription',
  'aria-placeholder',
  'aria-valuetext',
  'heading',
  'hint',
  'intro',
  'label',
  'placeholder',
  'submitLabel',
  'title',
])

/** Attributes that hold code or drawing, never words, however they look. */
const CODE_ATTRIBUTES = new Set(['class', 'd', 'href', 'id', 'points', 'src', 'style', 'transform', 'viewBox'])

const LETTER = /\p{L}/u

/** A string in code that reads as words for a person: "Sign in", "Moved to the Trash." */
const WORDS = /^\p{Lu}[\p{L}’'-]*(\s+[^\s]+)+$/u

function strip(markup: string, pattern: RegExp): string {
  return markup.replace(pattern, match => match.replace(/[^\n]/g, ' '))
}

/** The texts written into a file; `svelte` says whether it is a component. */
export function textsIn(source: string, svelte: boolean): string[] {
  if (!svelte) return inCode(source)
  const scripts = [...source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g)].map(match => match[1])
  let markup = strip(source, /<script\b[^>]*>[\s\S]*?<\/script>/g)
  markup = strip(markup, /<style\b[^>]*>[\s\S]*?<\/style>/g)
  markup = strip(markup, /<!--[\s\S]*?-->/g)
  return [...scripts.flatMap(inCode), ...inMarkup(markup)]
}

function inCode(code: string): string[] {
  const found: string[] = []
  // Comments are for developers.
  const bare = code.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:'"`])\/\/.*$/gm, '$1')
  for (const match of bare.matchAll(/'((?:[^'\\\n]|\\.)*)'|"((?:[^"\\\n]|\\.)*)"|`((?:[^`\\]|\\.)*)`/g)) {
    const raw = match[1] ?? match[2] ?? match[3] ?? ''
    // In a template, the filled-in parts are code.
    const text = raw.replace(/\$\{[^}]*\}/g, '')
    if (WORDS.test(text.trim()) && !NAMES.has(text.trim())) found.push(text.trim())
  }
  return found
}

/** Skips an expression in braces that starts at `at`, returning where it ends. */
function skipExpression(markup: string, at: number): number {
  let depth = 0
  for (let i = at; i < markup.length; i++) {
    const char = markup[i]
    if (char === '{') depth++
    else if (char === '}' && --depth === 0) return i + 1
    else if (char === "'" || char === '"' || char === '`') {
      const end = markup.indexOf(char, i + 1)
      if (end > 0) i = end
    }
  }
  return markup.length
}

function inMarkup(markup: string): string[] {
  const found: string[] = []
  const expressions: string[] = []
  let text = ''
  const flush = () => {
    const words = text.replace(/\s+/g, ' ').trim()
    if (LETTER.test(words) && !NAMES.has(words)) found.push(words)
    text = ''
  }
  let i = 0
  while (i < markup.length) {
    const char = markup[i]
    if (char === '{') {
      const end = skipExpression(markup, i)
      expressions.push(markup.slice(i + 1, end - 1))
      text += ' '
      i = end
    } else if (char === '<' && /[A-Za-z/!]/.test(markup[i + 1] ?? '')) {
      flush()
      i = tag(markup, i + 1, found, expressions)
    } else {
      text += char
      i++
    }
  }
  flush()
  // Strings in expressions, such as {busy ? 'Saving…' : 'Save'}, are code too.
  return [...found, ...expressions.flatMap(inCode)]
}

/** Reads a tag's attributes from just after its `<`, returning where it ends. */
function tag(markup: string, at: number, found: string[], expressions: string[]): number {
  let i = at
  while (i < markup.length && markup[i] !== '>') {
    if (markup[i] === '{') {
      const end = skipExpression(markup, i)
      expressions.push(markup.slice(i + 1, end - 1))
      i = end
      continue
    }
    const attribute = /^([\w:-]+)=("([^"]*)"|'([^']*)')/.exec(markup.slice(i))
    if (attribute) {
      const [whole, name, , double, single] = attribute
      const value = double ?? single ?? ''
      // A value with an expression in it, such as "btn {kind}", is the expression's.
      for (const inner of value.matchAll(/\{([^}]*)\}/g)) expressions.push(inner[1])
      const words = value.replace(/\{[^}]*\}/g, ' ').trim()
      if (LETTER.test(words) && !CODE_ATTRIBUTES.has(name) && (TEXT_ATTRIBUTES.has(name) || WORDS.test(words)) && !NAMES.has(words)) {
        found.push(`${name}="${words}"`)
      }
      i += whole.length
      continue
    }
    i++
  }
  return i + 1
}
