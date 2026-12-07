// A Thread about a passage of "Deploying to production", for 4-comments-backlinks-templates.md.
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
const call = async (operation, input) =>
  (await fetch(`/api/${operation}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input) })).json()
const page_id = (await call('search', { query: 'Deploying to production' })).results[0].page_id
// Only once, so taking the picture again does not show the Thread twice.
if ((await call('list_comments', { page_id })).threads.length === 0) {
  const thread = await call('add_comment', {
    page_id,
    quote: 'Release a canary.',
    text: 'How many servers should the canary go to first?',
  })
  await call('add_comment', { page_id, thread_id: thread.id, text: 'Two, then the rest after an hour without errors.' })
}
;[...document.querySelectorAll('a, button')].find(link => link.textContent.includes('Deploying to production')).click()
await sleep(2000)
const comments = document.querySelector('section.comments')
comments.scrollIntoView({ block: 'start' })
await sleep(300)
const kept = comments.getBoundingClientRect()
return { x: Math.floor(kept.left) - 16, y: Math.floor(kept.top) - 16, width: Math.ceil(kept.width) + 32, height: Math.min(Math.ceil(kept.height) + 32, 520) }
