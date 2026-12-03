import { afterEach, expect, test, vi } from 'vitest'
import { chooseBrowserLanguage, language, setAccountLanguage } from './i18n.svelte'
import { session } from './session.svelte'

const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))

afterEach(() => {
  chooseBrowserLanguage(null)
  setAccountLanguage(null)
})

test('"Same as browser" on the account also forgets a language chosen in this browser before signing in', async () => {
  chooseBrowserLanguage('de')
  call.mockResolvedValueOnce({ language: null })

  await session.chooseLanguage(null)

  expect(call).toHaveBeenCalledWith('set_language', { language: null })
  expect(language.browser).toBeNull()
})
