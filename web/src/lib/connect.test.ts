import { expect, test } from 'vitest'
import { connectionRequest, pieces } from './connect'

test('the consent page reads the request the app sent', () => {
  const query =
    '?client_id=c1&redirect_uri=https%3A%2F%2Fclaude.ai%2Fapi%2Fmcp%2Fauth_callback&code_challenge=abc&code_challenge_method=S256&state=a%20b&scope=turtle%3Aread%20turtle%3Awrite'
  expect(connectionRequest(query)).toEqual({
    client_id: 'c1',
    redirect_uri: 'https://claude.ai/api/mcp/auth_callback',
    code_challenge: 'abc',
    code_challenge_method: 'S256',
    state: 'a b',
    scope: 'turtle:read turtle:write',
  })
})

test('what the app left out stays out', () => {
  expect(connectionRequest('?client_id=c1')).toEqual({
    client_id: 'c1',
    redirect_uri: null,
    code_challenge: null,
    code_challenge_method: null,
    state: null,
    scope: null,
  })
})

test('without a client ID the request names no client', () => {
  expect(connectionRequest('').client_id).toBe('')
  expect(connectionRequest('?state=x').client_id).toBe('')
})

test('a text comes in pieces, with the marked values apart wherever the sentence puts them', () => {
  expect(pieces('authorize_screen.answer_goes_to', { domain: 'claude.ai' })).toEqual([
    { text: 'Your answer goes to ' },
    { text: 'claude.ai', name: 'domain' },
    { text: '. Allow only if that is the app you are connecting.' },
  ])
})

test('values that are not marked are filled in as words', () => {
  expect(
    pieces('connect_ai_screen.token_way', { link: 'Connected apps' }, { header: 'Authorization: Bearer …' }).map(piece => piece.name),
  ).toEqual([undefined, 'link', undefined])
})
