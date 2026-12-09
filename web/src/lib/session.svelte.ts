import { chooseBrowserLanguage, setAccountLanguage } from './i18n.svelte'
import { call } from './ops'
import type { Demo, InterfaceLanguage, Limits, Member, OfferedProvider, Release } from './operations.gen'

let loaded = $state(false)
let setupRequired = $state(false)
let sendsMail = $state(false)
let member = $state.raw<Member | null>(null)
let demo = $state.raw<Demo | null>(null)
let isPublic = $state(false)
let identityProvider = $state.raw<OfferedProvider | null>(null)
let release = $state.raw<Release | null>(null)
let limits = $state.raw<Limits | null>(null)
let commentMails = $state(true)
let passwordSignIn = $state(false)

/** Who is signed in, and whether the installation still needs its first account. */
export const session = {
  get loaded() {
    return loaded
  },
  get setupRequired() {
    return setupRequired
  },
  /** Whether Turtle mails invitations and password reset links. */
  get sendsMail() {
    return sendsMail
  },
  get member() {
    return member
  },
  /** What a demo tells everyone; null when this Turtle is not a demo. */
  get demo() {
    return demo
  },
  /** Whether this is a Public Turtle: anyone can read it without an account, and search engines find it. */
  get public() {
    return isPublic
  },
  /** The Identity Provider people may sign in through; null when none is set up. */
  get identityProvider() {
    return identityProvider
  },
  /** Whether someone reads a Public Turtle without an account: they can read, and nothing else. */
  get reader() {
    return isPublic && member === null
  },
  /** Which Release of Turtle this is; null until someone is signed in. */
  get release() {
    return release
  },
  /** The largest file and ZIP this Turtle accepts; null until someone is signed in. */
  get limits() {
    return limits
  },
  /** Whether Turtle mails the signed-in Member about Comments, when it sends mail. */
  get commentMails() {
    return commentMails
  },
  /** Whether the signed-in Member or Guest signs in with a password, and so can change it. */
  get passwordSignIn() {
    return passwordSignIn
  },
  /** Asks the server. Called once on start; the operations below keep it current afterwards. */
  async load() {
    const current = await call('get_session', {})
    setupRequired = current.setup_required
    sendsMail = current.sends_mail
    member = current.member ?? null
    demo = current.demo ?? null
    isPublic = current.public
    identityProvider = current.identity_provider ?? null
    release = current.release ?? null
    limits = current.limits ?? null
    commentMails = current.comment_mails ?? true
    passwordSignIn = current.password_sign_in ?? false
    setAccountLanguage(current.language)
    loaded = true
  },
  /** Takes in the Member an operation has just signed in. */
  signedIn(newcomer: Member) {
    setupRequired = false
    member = newcomer
    // The server names the Release and the limits only to those signed in.
    void call('get_session', {}).then(current => {
      release = current.release ?? null
      limits = current.limits ?? null
      commentMails = current.comment_mails ?? true
      passwordSignIn = current.password_sign_in ?? false
      setAccountLanguage(current.language)
    })
  },
  async signOut() {
    await call('sign_out', {})
    member = null
    release = null
    limits = null
    commentMails = true
    passwordSignIn = false
    setAccountLanguage(null)
  },
  /**
   * Chooses the language on the account, so it follows the Member to every
   * browser; null follows the browser. It also forgets a language chosen in
   * this browser before signing in, so "Same as browser" means the browser's
   * settings, which is what the account menu says.
   */
  async chooseLanguage(choice: InterfaceLanguage | null) {
    const current = await call('set_language', { language: choice })
    if (choice === null) chooseBrowserLanguage(null)
    setAccountLanguage(current.language)
  },
  /** Chooses on the account whether Turtle mails the Member about Comments. */
  async chooseCommentMails(on: boolean) {
    const current = await call('set_comment_mails', { comment_mails: on })
    commentMails = current.comment_mails ?? on
  },
}
