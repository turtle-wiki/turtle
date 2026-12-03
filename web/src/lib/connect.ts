import { t, type MessageKey } from './i18n.svelte'
import type { Values } from './message'
import type { Operations } from './operations.gen'

/** An app's request to connect, as the consent page answers it. */
export type ConnectionRequest = Omit<Operations['answer_connection_request']['input'], 'allow' | 'only_reading' | 'area_ids'>

/**
 * Reads the request an app sent to Turtle's authorization endpoint, which
 * passes it on in the consent page's address. Without a client ID it names
 * no client, and Turtle says the request is not valid, as it does for any
 * client it does not know.
 */
export function connectionRequest(query: string): ConnectionRequest {
  const parameters = new URLSearchParams(query)
  return {
    client_id: parameters.get('client_id') ?? '',
    redirect_uri: parameters.get('redirect_uri'),
    code_challenge: parameters.get('code_challenge'),
    code_challenge_method: parameters.get('code_challenge_method'),
    state: parameters.get('state'),
    scope: parameters.get('scope'),
  }
}

/** A piece of a text from the catalogue: plain words, or with `name` a value shown in markup of its own. */
export type Piece = { text: string; name?: string }

/**
 * The text of `key` in pieces, so that the values in `marked` can be shown in
 * markup of their own, such as in <strong>, <code> or a link, wherever the
 * language puts them in the sentence. `values` are filled in as plain words.
 */
export function pieces(key: MessageKey, marked: Record<string, string>, values: Values = {}): Piece[] {
  const names = Object.keys(marked)
  const standIns = Object.fromEntries(names.map((name, index) => [name, `\u{E000}${index}\u{E001}`]))
  return t(key, { ...values, ...standIns })
    .split(/\u{E000}(\d+)\u{E001}/u)
    .flatMap((text, index): Piece[] => {
      if (index % 2 === 0) return text ? [{ text }] : []
      const name = names[Number(text)]
      return [{ text: marked[name], name }]
    })
}
