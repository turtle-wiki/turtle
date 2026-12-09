// The appearance chosen in this browser applies before the first paint, so
// the other one never flashes: index.html loads this file in its head, and
// the browser paints nothing until it has run. appearance.svelte.ts keeps
// the choice, under the same key and in the same attribute.
try {
  const choice = localStorage.getItem('turtle-appearance')
  if (choice === 'light' || choice === 'dark') document.documentElement.dataset.appearance = choice
} catch {
  // Without storage the system decides.
}
