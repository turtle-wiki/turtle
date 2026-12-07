// The "?" of the search field opened beside the results of a query in the syntax, for 2-search.md.
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
const field = document.querySelector('[role="search"] input')
field.focus()
// A window in the background gets no focus events, which the search box waits for.
field.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
field.value = 'area:Platform canary -#ops'
field.dispatchEvent(new Event('input', { bubbles: true }))
await sleep(1200)
document.querySelector('[role="search"] button.help').click()
await sleep(500)
const results = document.querySelector('[role="search"] .results').getBoundingClientRect()
const help = document.querySelector('.syntax:popover-open').getBoundingClientRect()
return { x: 0, y: 0, width: Math.ceil(Math.max(results.right, help.right)) + 16, height: Math.ceil(Math.max(results.bottom, help.bottom)) + 16 }
