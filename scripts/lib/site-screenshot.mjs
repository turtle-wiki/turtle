// The part of scripts/site-screenshot.sh that drives Chrome: signs in to a
// seeded Turtle, goes where the picture is taken, runs what prepares it and
// saves the picture as a PNG. It speaks Chrome's DevTools protocol itself,
// so the repository needs no browser automation library for it.

import { readFileSync, writeFileSync } from 'node:fs'

const [, , chrome, base, account, path, out, prepare] = process.argv

/** The size every screenshot on the site has, at one device pixel per pixel. */
const SIZE = { width: 1450, height: 840 }

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

/** The page Chrome opened, once Chrome answers. */
async function openedPage() {
  for (let tries = 0; tries < 50; tries++) {
    try {
      const pages = await fetch(`${chrome}/json/list`).then(answer => answer.json())
      const page = pages.find(page => page.type === 'page')
      if (page) return page.webSocketDebuggerUrl
    } catch {
      // Chrome is still starting.
    }
    await sleep(200)
  }
  throw new Error('Chrome did not start.')
}

const socket = new WebSocket(await openedPage())
await new Promise((resolve, reject) => {
  socket.onopen = resolve
  socket.onerror = () => reject(new Error('Chrome could not be reached.'))
})
let sent = 0
const answers = new Map()
socket.onmessage = event => {
  const message = JSON.parse(event.data)
  answers.get(message.id)?.(message)
  answers.delete(message.id)
}

function send(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = ++sent
    answers.set(id, message => (message.error ? reject(new Error(`${method}: ${message.error.message}`)) : resolve(message.result)))
    socket.send(JSON.stringify({ id, method, params }))
  })
}

/** Runs the body of an async function in the page and gives what it returns. */
async function inPage(body) {
  const ran = await send('Runtime.evaluate', { expression: `(async () => { ${body}\n})()`, awaitPromise: true, returnByValue: true })
  if (ran.exceptionDetails) throw new Error(`In the page: ${ran.exceptionDetails.exception?.description ?? ran.exceptionDetails.text}`)
  return ran.result.value
}

/** Goes to an address of the app and waits until the page has settled. */
async function go(to) {
  await send('Page.navigate', { url: base + to })
  await sleep(1500)
}

await send('Emulation.setDeviceMetricsOverride', { ...SIZE, deviceScaleFactor: 1, mobile: false })
await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] })
// Signing in needs a page of the app to send from.
await go('/')
const signedIn = await inPage(
  `return (await fetch('/api/sign_in', { method: 'POST', headers: { 'content-type': 'application/json' }, body: ${JSON.stringify(readFileSync(account, 'utf8'))} })).status`,
)
if (signedIn !== 200) throw new Error(`Signing in to ${base} failed with status ${signedIn}. Is this the Turtle that TURTLE_DATA was seeded for?`)
await go(path)
/** The part of the window to keep, if what prepared the picture said so. */
let clip
if (prepare) {
  const kept = await inPage(readFileSync(prepare, 'utf8'))
  if (kept !== undefined && kept !== null) {
    if (!['x', 'y', 'width', 'height'].every(side => typeof kept[side] === 'number')) {
      throw new Error(`${prepare} returned ${JSON.stringify(kept)}, not the part of the window to keep as {x, y, width, height}.`)
    }
    clip = { scale: 1, ...kept }
  }
  // What it opened has faded in.
  await sleep(600)
}
const shot = await send('Page.captureScreenshot', { format: 'png', ...(clip && { clip }) })
writeFileSync(out, Buffer.from(shot.data, 'base64'))
socket.close()
