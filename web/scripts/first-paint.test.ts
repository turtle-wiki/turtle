// The server's Content Security Policy lets only script files of Turtle's
// own run (issue #280), so index.html holds no inline script. The
// appearance chosen in this browser still has to apply before the first
// paint: a script file in <head> that the browser waits for does that.
// What the file does is tested with the module that keeps the choice, in
// src/lib/appearance.test.ts.

import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test } from 'vitest'

const INDEX = readFileSync(fileURLToPath(new URL('../index.html', import.meta.url)), 'utf8')

/** Every script of index.html: its attributes, what it holds, and whether it is in the head. */
function scripts(): { attributes: string; content: string; inHead: boolean }[] {
  const headEnds = INDEX.indexOf('</head>')
  return [...INDEX.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/g)].map(found => ({
    attributes: found[1],
    content: found[2].trim(),
    inHead: found.index < headEnds,
  }))
}

test('index.html holds no inline script, which the policy would refuse', () => {
  expect(scripts().length).toBeGreaterThan(0)
  for (const script of scripts()) {
    expect(script.attributes).toMatch(/\bsrc="\/[^"]+"/)
    expect(script.content).toBe('')
  }
  // Nor a script in an attribute.
  expect(INDEX).not.toMatch(/\son[a-z]+\s*=/i)
  expect(INDEX).not.toMatch(/javascript:/i)
})

test('the browser waits for the appearance script before it paints', () => {
  const appearance = scripts().filter(script => script.attributes.includes('src="/appearance.js"'))
  expect(appearance).toHaveLength(1)
  expect(appearance[0].inHead).toBe(true)
  // A module, or a script marked async or defer, would run after the first paint.
  expect(appearance[0].attributes).not.toMatch(/\b(async|defer|type)\b/)
})
