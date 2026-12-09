/*
 * Run before every test file (vite.config.ts names it). The web app shows
 * the first of the browser's languages it has, and under Node those come
 * from the machine's locale, so on a computer set to German every test
 * would see German. Here the browser speaks English, whatever the machine
 * does; a test about another language chooses it, with chooseBrowserLanguage.
 * test-setup.test.ts fails if this file stops being run.
 */
Object.defineProperty(navigator, 'languages', { value: ['en'], configurable: true })
Object.defineProperty(navigator, 'language', { value: 'en', configurable: true })
