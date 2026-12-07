// The find bar with its replace row on "Comments, Backlinks and Templates", for 3-find-and-replace.md.
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
;[...document.querySelectorAll('a, button')].find(link => link.textContent.includes('Comments, Backlinks and Templates')).click()
await sleep(2000)
// The shortcut for the replace row as the find bar reads it: ⌘⌥F on a Mac, where Chrome may run headless too, else Ctrl+H.
const mac = /Mac|iPhone|iPad/.test(navigator.platform)
const replace = mac ? { key: 'ƒ', code: 'KeyF', metaKey: true, altKey: true } : { key: 'h', code: 'KeyH', ctrlKey: true }
document.body.dispatchEvent(new KeyboardEvent('keydown', { ...replace, bubbles: true }))
await sleep(500)
const type = (label, text) => {
  const input = document.querySelector(`.find input[aria-label="${label}"]`)
  input.value = text
  input.dispatchEvent(new Event('input', { bubbles: true }))
}
type('Find in Page', 'Page')
type('Replace with', 'Note')
await sleep(800)
const page = document.querySelector('article.page').getBoundingClientRect()
return { x: Math.floor(page.left), y: 0, width: Math.ceil(page.width), height: 560 }
