// The command palette opened on "Deploying to production", for 1-commands.md.
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
;[...document.querySelectorAll('a, button')].find(link => link.textContent.includes('Deploying to production')).click()
await sleep(1500)
const field = document.querySelector('[role="search"] input')
field.focus()
// A window in the background gets no focus events, which the search box waits for.
field.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
field.value = '>'
field.dispatchEvent(new Event('input', { bubbles: true }))
await sleep(800)
const results = document.querySelector('[role="search"] .results').getBoundingClientRect()
return { x: 0, y: 0, width: 500, height: Math.ceil(results.bottom) + 16 }
