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

test('turning the mails about Comments off is kept as the server answers', async () => {
  expect(session.commentMails).toBe(true)
  call.mockResolvedValueOnce({ comment_mails: false })

  await session.chooseCommentMails(false)

  expect(call).toHaveBeenCalledWith('set_comment_mails', { comment_mails: false })
  expect(session.commentMails).toBe(false)
})
