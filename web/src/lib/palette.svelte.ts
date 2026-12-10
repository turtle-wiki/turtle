/*
 * The command palette a search field becomes once its text starts with `>`
 * (commands.ts decides what it lists, and settings.ts which Settings pages,
 * which it opens). Choosing a command runs it, or first
 * asks in the same field for what it needs: a text such as a title, or a
 * choice from a list typed to filter, and one answer can lead to the next
 * question. What follows a command is what follows
 * the same action from a menu: the new Page opens, the tree shows the new
 * title, and so on.
 */
import { toast } from 'svelte-sonner'
import { availableCommands, commandFilter, listCommands, matches, readRecent, rememberRun, type Command, type CommandId } from './commands'
import { areaName } from './areaName'
import { copyMarkdown } from './copyPage'
import { oneLine } from './comments'
import { createAndShow, duplicateAndShow, markTemplate, renameAndShow, trashAndLeave } from './entryActions'
import { exportPdfToFile, exportToFile } from './exporting'
import { language, t } from './i18n.svelte'
import { LANGUAGE_NAMES, LANGUAGES, type Language } from './language'
import { liveSearch } from './liveSearch.svelte'
import { moveEntry, placesBeneath, writableAreas } from './move'
import { navigation } from './navigation.svelte'
import { call, OperationError } from './ops'
import { hasSubpages, pdfExportInput } from './pdfExport'
import type { Area, Entry, Place, SearchResult } from './operations.gen'
import { router } from './router.svelte'
import { areaAddress, areaSettingsAddress, pageAddress, profileAddress } from './routes'
import { moveMark, place } from './search'
import { session } from './session.svelte'
import { settingsPagesFor, type SettingsPage } from './settings'
import { reportFailure } from './toasts'
import { above, findEntry } from './tree'
import { authorName } from './versions'
import { ui } from './ui.svelte'

/** What an answer leads to: the next thing the command asks for, or nothing once it has run. */
type Next = Promise<Step | void>

/** Something to pick from the list while a command asks for a choice. */
export type Choice = { key: string; name: string; detail?: string; pick: () => Next }

/** What a command asks for before it runs. */
export type Step =
  | { kind: 'text'; label: string; initial: string; submit: (text: string) => Next }
  | {
      kind: 'choice'
      label: string
      choices: Choice[]
      /** What to say when there is nothing to choose from at all. */
      empty?: string
      /** Where the choices go on with Pages the search finds for what is typed, as in moving: the choice a result offers, or null for none. */
      found?: (result: SearchResult) => Choice | null
    }

/** One line of the list: a command, or a choice while a command asks for one, and its position in the whole list. */
export type Option = { key: string; name: string; detail?: string; index: number; choose: () => void }

/** The lines of the list under a heading. */
export type Group = { key: string; label: string; options: Option[] }

/** Where the person is: the Area being looked at, and the open Page with the Area it is in. */
type Context = { area?: Area; page?: Entry }

/** The most choices listed at once; typing finds the others. */
const MOST_CHOICES = 50

/** How much of a Comment names its Thread in the list. */
const THREAD_BEGINNING = 80

const RECENT_KEY = 'turtle.recentCommands'

function storedRecent(): CommandId[] {
  try {
    return readRecent(localStorage.getItem(RECENT_KEY))
  } catch {
    return []
  }
}

function storeRecent(recent: CommandId[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(recent))
  } catch {
    // Without storage the palette starts from the fixed order next time.
  }
}

/** Counts the Groups created from a palette, so a Groups screen already open loads its list again. */
export const groupsCreated = $state({ count: 0 })

/** The commands run last, shared by every palette: the sidebar's and the search screen's are on the screen at once. */
let recent = $state.raw<CommandId[]>(storedRecent())

/** The open Page as its Area's tree has it, with the Role held on it, or the Area on the screen. */
function context(): Context {
  const route = router.route
  const areas = navigation.areas ?? []
  if (route.screen === 'page') {
    for (const area of areas) {
      const page = findEntry(navigation.tree(area.id) ?? [], route.id)
      if (page) return { area, page }
    }
    // Until the Page's tree has loaded, its Role is not known, but the Area it is in is.
    const open = ui.openPage
    return open?.id === route.id ? { area: areas.find(area => area.id === open.areaId) } : {}
  }
  if (route.screen === 'area') return { area: areas.find(area => area.id === route.id) }
  if (route.screen === 'area-settings') return { area: areas.find(area => area.id === route.areaId) }
  return {}
}

function text(label: string, submit: (text: string) => Next, initial = ''): Step {
  return { kind: 'text', label, initial, submit }
}

/** The step a command asks for before it runs, or what it runs at once. */
async function begin(id: CommandId, { area, page }: Context): Promise<Step | (() => Promise<void>)> {
  if (page && area) {
    switch (id) {
      case 'new-page':
        return text(t('entry_menu.new_page_label', { title: page.title }), title => createAndShow('page', area, page, title.trim()))
      case 'new-page-from-template':
        return startingFrom(area, templateId =>
          text(t('entry_menu.new_page_label', { title: page.title }), title => createAndShow('page', area, page, title.trim(), templateId)),
        )
      case 'new-folder':
        return text(t('entry_menu.new_folder_label', { title: page.title }), title => createAndShow('folder', area, page, title.trim()))
      case 'rename':
        return text(t('entry_menu.rename_label', { title: page.title }), title => renameAndShow(page, area, title.trim()), page.title)
      case 'duplicate':
        return () => duplicateAndShow(page, area)
      case 'move':
        return moving(page)
      case 'make-template':
        return () => markTemplate(page, area, 'area')
      case 'make-workspace-template':
        return () => markTemplate(page, area, 'workspace')
      case 'stop-template':
        return () => markTemplate(page, area, null)
      case 'comment':
        return text(t('comments.field_label'), async comment => {
          // The Comment shows once the Page's connection reports it, as when someone else writes one.
          await call('add_comment', { page_id: page.id, text: comment, thread_id: null })
        })
      case 'resolve-thread':
        return resolving(page)
      case 'add-tag':
        return text(t('tags.new_label'), async tag => {
          // The Tag shows once the Page's connection reports it, as when it is added beside the title.
          await call('add_tag', { page_id: page.id, tag })
        })
      case 'export-markdown':
        return exportingMarkdown({ area_id: area.id, entry_id: page.id }, page.title)
      case 'export-pdf':
        return exportingPdf(area, page)
      case 'copy-markdown':
        return async () => {
          await copyMarkdown(page, location.origin, navigator.clipboard, () =>
            call('get_page_markdown', { page_id: page.id }).then(found => new Response(found.markdown)),
          )
        }
      case 'trash':
        return () => trashAndLeave(page, area)
    }
  }
  if (area) {
    switch (id) {
      case 'new-page-at-top':
        return text(t('sidebar.new_page_label', { area: areaName(area) }), title => createAndShow('page', area, undefined, title.trim()))
      case 'new-page-at-top-from-template':
        return startingFrom(area, templateId =>
          text(t('sidebar.new_page_label', { area: areaName(area) }), title => createAndShow('page', area, undefined, title.trim(), templateId)),
        )
      case 'new-folder-at-top':
        return text(t('sidebar.new_folder_label', { area: areaName(area) }), title => createAndShow('folder', area, undefined, title.trim()))
      case 'rename-area':
        return text(
          t('area_screen.name_label'),
          async name => {
            await call('rename_area', { id: area.id, name: name.trim() })
            await navigation.refreshAreas()
          },
          area.name,
        )
      case 'export-area-markdown':
        return exportingMarkdown({ area_id: area.id }, area.name)
      case 'area-settings':
        return async () => router.navigate(areaSettingsAddress(area.id, area.name))
    }
  }
  switch (id) {
    case 'new-area':
      return text(t('sidebar.new_area_label'), async name => {
        const created = await call('create_area', { name: name.trim() })
        await navigation.refreshAreas()
        router.navigate(areaAddress(created.id, created.name))
      })
    case 'new-quick-note':
      return text(t('quick_notes.title_label'), async title => {
        const saved = await call('create_quick_note', { title: title.trim() })
        // The Area's tree in the sidebar gets the new Page if it is open there.
        if (navigation.tree(saved.area.id)) navigation.loadTree(saved.area.id).catch(() => {})
        router.navigate(pageAddress(saved.id, saved.title))
      })
    case 'change-language':
      return choosingLanguage()
    case 'invite-member':
      return text(t('account.email'), invite)
    case 'create-group':
      return text(t('groups_screen.new_name_label'), async name => {
        await call('create_group', { name: name.trim() })
        groupsCreated.count++
        if (router.route.screen !== 'settings' || router.route.page !== 'groups') router.navigate('/settings/workspace/groups')
      })
  }
  // The command was listed for a Page or Area that is no longer on the screen.
  return async () => {}
}

/** Where an Entry can go: the top of each Area where the person holds Write, what its loaded tree holds, and the Pages the search finds there. */
function moving(entry: Entry): Step {
  const areas = writableAreas(navigation.areas ?? [])
  const moveTo = (to: Place) => () => moveEntry(entry, to, areaIds => navigation.reloadTrees(areaIds))
  const choices = areas.flatMap(area => {
    const tree = navigation.tree(area.id) ?? []
    const beneath = placesBeneath(tree, entry.id).map(({ entry: there }) => ({
      key: there.id,
      name: there.title,
      detail: place({ area_name: areaName(area), path: above(tree, there.id).map(id => findEntry(tree, id)?.title ?? '') }),
      pick: moveTo({ area_id: area.id, parent_id: there.id }),
    }))
    return [{ key: `top:${area.id}`, name: t('move_dialog.top_of', { area: areaName(area) }), pick: moveTo({ area_id: area.id }) }, ...beneath]
  })
  return {
    kind: 'choice',
    label: t('move_dialog.heading', { title: entry.title }),
    choices,
    found: result =>
      // Like the tree's places, the search offers nothing beneath the Entry itself, where it cannot go.
      !findEntry([entry], result.page_id) && areas.some(area => area.id === result.area_id)
        ? { key: result.page_id, name: result.title, detail: place(result), pick: moveTo({ area_id: result.area_id, parent_id: result.page_id }) }
        : null,
  }
}

/**
 * The Templates a new Page in an Area can start from, as its dialog
 * (NameDialog.svelte) offers them; the one picked leads to `then`. Unlike the
 * dialog, which can still create an empty Page, Templates that cannot be
 * listed are a failure here, not "no Template".
 */
async function startingFrom(area: Area, then: (templateId: string) => Step): Promise<Step> {
  const { templates } = await call('list_templates', { area_id: area.id })
  return {
    kind: 'choice',
    label: t('templates.start_from'),
    empty: t('command_palette.no_template'),
    choices: templates.map(template => ({
      key: template.id,
      name: template.template === 'area' ? template.title : t('templates.option_in_area', { title: template.title, area: template.area_name }),
      detail: t(template.template === 'area' ? 'templates.mark_area' : 'templates.mark_workspace'),
      pick: async () => then(template.id),
    })),
  }
}

/** The open Threads of a Page that the person may resolve, each by how its first Comment begins and who wrote it. */
async function resolving(page: Entry): Promise<Step> {
  const { threads } = await call('list_comments', { page_id: page.id, include_resolved: false })
  return {
    kind: 'choice',
    label: t('command_palette.resolve_thread_label'),
    empty: t('command_palette.no_thread'),
    choices: threads
      .filter(thread => thread.may_resolve && thread.resolved_at == null)
      .map(thread => {
        const [first] = thread.comments
        const begins = first.deleted ? t('comments.deleted') : oneLine(first.paragraphs, t('page_link.no_access'))
        // Cut by characters, not UTF-16 units, so an emoji is not split in two.
        const characters = Array.from(begins)
        return {
          key: thread.id,
          name: characters.length > THREAD_BEGINNING ? `${characters.slice(0, THREAD_BEGINNING).join('').trimEnd()}…` : begins,
          detail: first.author ? authorName(first.author) : undefined,
          pick: async () => {
            // The Thread goes from the Page once its connection reports it, as when someone else resolves one.
            await call('resolve_thread', { page_id: page.id, thread_id: thread.id })
          },
        }
      }),
  }
}

/** An Export as Markdown, without the Comments on its Pages or, if chosen, with them. */
function exportingMarkdown(what: { area_id: string; entry_id?: string }, title: string): Step {
  return {
    kind: 'choice',
    label: t('markdown_export_dialog.heading', { title }),
    choices: [false, true].map(comments => ({
      key: comments ? 'with-comments' : 'without-comments',
      name: t(comments ? 'markdown_export_dialog.with_comments' : 'markdown_export_dialog.without_comments'),
      pick: () => exportToFile({ ...what, comments }, title),
    })),
  }
}

/**
 * A PDF of the Subtree of a Page, as its dialog (PdfExportDialog.svelte) makes
 * it: for a Page with subpages, with them or without, chosen first; then in
 * the PDF Style chosen when there is more than one, with the subtitle asked
 * for last, which may be left empty.
 */
async function exportingPdf(area: Area, page: Entry): Promise<Step> {
  if (!hasSubpages(page)) return stylingPdf(area, page, true)
  return {
    kind: 'choice',
    label: t('pdf_export_dialog.subpages'),
    choices: [true, false].map(include_subpages => ({
      key: include_subpages ? 'with-subpages' : 'only-this-page',
      name: t(include_subpages ? 'pdf_export_dialog.with_subpages' : 'pdf_export_dialog.only_this_page'),
      pick: () => stylingPdf(area, page, include_subpages),
    })),
  }
}

async function stylingPdf(area: Area, page: Entry, include_subpages: boolean): Promise<Step> {
  const subtitled = (pdf_style_id?: string) =>
    text(`${t('pdf_export_dialog.subtitle')} ${t('pdf_export_dialog.optional')}`, subtitle =>
      exportPdfToFile(pdfExportInput({ area_id: area.id, entry_id: page.id }, { subtitle, pdf_style_id, include_subpages })),
    )
  let styles
  try {
    styles = (await call('list_pdf_styles', {})).pdf_styles
  } catch {
    // Without the list, the PDF is made with the default PDF Style.
    return subtitled()
  }
  if (styles.length < 2) return subtitled()
  const ordered = [...styles.filter(style => style.is_default), ...styles.filter(style => !style.is_default)]
  return {
    kind: 'choice',
    label: t('pdf_export_dialog.pdf_style'),
    choices: ordered.map(style => ({
      key: style.id,
      name: style.is_default ? t('pdf_export_dialog.default_style', { name: style.name }) : style.name,
      pick: async () => subtitled(style.id),
    })),
  }
}

function choosingLanguage(): Step {
  const options: (Language | null)[] = [null, ...LANGUAGES]
  return {
    kind: 'choice',
    label: t('language.label'),
    choices: options.map(choice => ({
      key: choice ?? 'browser',
      name: choice ? LANGUAGE_NAMES[choice] : t('language.same_as_browser'),
      detail: language.account === choice ? t('command_palette.current') : undefined,
      pick: () => session.chooseLanguage(choice),
    })),
  }
}

/** Invites someone; a link that was not mailed goes on the clipboard, to be passed on. */
async function invite(email: string) {
  const link = await call('invite_member', { email })
  if (link.mailed_to) {
    toast(t('members_screen.mailed_to', { email: link.mailed_to }))
    return
  }
  const address = location.origin + (link.address ?? '')
  const shown = email.trim()
  try {
    await navigator.clipboard.writeText(address)
    toast(t('command_palette.invitation_copied', { email: shown }), { description: address })
  } catch {
    toast(t('command_palette.invitation_not_copied', { email: shown }), { description: address, duration: Infinity })
  }
}

/**
 * The palette of a search field whose text is `field.value`. Call it while
 * the field's component is being set up. `finished` is called once a command
 * has run, with the field emptied, to take the focus from it.
 */
export function commandPalette(field: { readonly value: string; set(value: string): void }, finished: () => void) {
  let step = $state.raw<Step | null>(null)
  /** What followed the `>` when the first step began, to go back to. */
  let filterBefore = ''
  /** The steps answered on the way to this one, each with the text its answer was typed as, to step back to. */
  let answered: { step: Step; typed: string }[] = []
  let ran: CommandId | null = null
  /** Counts the times the palette was left, so a command still being begun then does not ask afterwards. */
  let left = 0
  let error = $state<string | null>(null)
  let busy = $state(false)
  let marked = $state(0)

  const filter = $derived(commandFilter(field.value))
  const active = $derived(step !== null || filter !== null)
  const here = $derived(context())
  const commands = $derived(
    filter === null ? [] : availableCommands({ member: session.member, area: here.area, page: here.page }),
  )
  const search = liveSearch(() => ({ query: step?.kind === 'choice' && step.found ? field.value : '' }))

  /** The commands or choices listed, under their headings, with what each runs. */
  const listed = $derived.by(() => {
    const groups: { key: string; label: string; items: { key: string; name: string; detail?: string; choose: () => void }[] }[] = []
    if (step?.kind === 'choice') {
      const typed = field.value
      const choices = step.choices.filter(choice => matches(`${choice.name} ${choice.detail ?? ''}`, typed))
      const found = step.found
      if (found && typed.trim() && search.answered === typed.trim()) {
        for (const result of search.results ?? []) {
          const choice = found(result)
          if (choice && !choices.some(known => known.key === choice.key)) choices.push(choice)
        }
      }
      groups.push({
        key: 'choices',
        label: step.label,
        items: choices.slice(0, MOST_CHOICES).map(choice => ({ ...choice, choose: () => void settle(choice.pick) })),
      })
    } else if (filter !== null) {
      const nameOf = (command: Command) => t(command.name)
      const { recent: first, rest } = listCommands(commands, filter, nameOf, recent)
      const headings = {
        page: here.page?.title ?? '',
        area: here.area ? areaName(here.area) : '',
        workspace: t('command_palette.everywhere'),
      }
      const item = (command: Command) => ({ key: command.id, name: nameOf(command), choose: () => void choose(command) })
      // Away from its heading, a command says what it concerns: "Rename…" is the Page's or the Area's.
      const recentItem = (command: Command) => ({ ...item(command), detail: headings[command.scope] })
      if (first.length) groups.push({ key: 'recent', label: t('command_palette.recent'), items: first.map(recentItem) })
      for (const scope of ['page', 'area', 'workspace'] as const) {
        const inScope = rest.filter(command => command.scope === scope)
        if (inScope.length) groups.push({ key: scope, label: headings[scope], items: inScope.map(item) })
      }
      // The Settings pages come last: opening one runs no operation, so they are no commands.
      const member = session.member
      const pages = (member ? settingsPagesFor(member, session.passwordSignIn) : [])
        .map(page => ({ key: `settings:${page.id}`, name: t('settings.palette_entry', { page: t(page.paletteName ?? page.name) }), choose: () => openSettings(page) }))
        .filter(page => matches(page.name, filter))
      if (pages.length) groups.push({ key: 'settings', label: t('settings.heading'), items: pages })
    }
    let index = 0
    return groups.map(group => ({
      key: group.key,
      label: group.label,
      options: group.items.map(entry => ({ ...entry, index: index++ })),
    }))
  })
  const options = $derived(listed.flatMap(group => group.options))

  function openSettings(page: SettingsPage) {
    const member = session.member
    if (!member) return
    reset()
    field.set('')
    finished()
    router.navigate(page.address ?? profileAddress(member.id, member.name))
  }

  function reset() {
    step = null
    answered = []
    ran = null
    error = null
    marked = 0
  }

  function done() {
    if (ran) {
      recent = rememberRun(recent, ran)
      storeRecent(recent)
    }
    reset()
    field.set('')
    finished()
  }

  async function choose(command: Command) {
    if (busy) return
    error = null
    busy = true
    const leftBefore = left
    let begun: Step | (() => Promise<void>)
    try {
      begun = await begin(command.id, here)
    } catch (caught) {
      // What a command asks for could not be read, such as the Threads of a Page: the commands stay, to try again.
      // A command left while it was beginning says nothing afterwards.
      if (left === leftBefore) error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
      return
    } finally {
      busy = false
    }
    ran = command.id
    if (typeof begun === 'function') {
      done()
      await begun()
      return
    }
    // A command that runs at once still runs, but one left while it was beginning asks for nothing.
    if (left !== leftBefore) {
      ran = null
      return
    }
    filterBefore = filter ?? ''
    ask(begun)
  }

  /** Puts a question in the field, with what it starts from. */
  function ask(asked: Step, typed = asked.kind === 'text' ? asked.initial : '') {
    step = asked
    marked = 0
    field.set(typed)
  }

  /**
   * Runs what was asked for, or goes on to what the command asks next; a
   * refusal is shown in the palette, which stays open to try again.
   */
  async function settle(run: () => Next) {
    if (busy || !step) return
    busy = true
    error = null
    const from = { step, typed: field.value }
    const leftBefore = left
    try {
      const next = await run()
      // As with a command left while it was beginning, an answer left meanwhile asks for nothing
      // more, and leaves the field and the focus to what the person went on to.
      if (left !== leftBefore) return
      if (!next) done()
      else {
        answered.push(from)
        ask(next)
      }
    } catch (caught) {
      // Left meanwhile, the palette no longer shows a refusal, so a toast says it.
      if (left !== leftBefore) reportFailure(caught, t('common.something_went_wrong'))
      else error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  return {
    /** Whether the field is the palette: its text starts with `>`, or a command is asking for something. */
    get active() {
      return active
    },
    /** What the command being run asks for, if it asks. */
    get step() {
      return step
    },
    get groups(): Group[] {
      return listed
    },
    /** How many commands there are here at all, whatever is typed. */
    get available() {
      return commands.length
    },
    get marked() {
      return marked
    },
    /** Why the last thing asked for did not happen. */
    get error() {
      return error
    },
    get busy() {
      return busy
    },
    /** To be called when the text in the field changes by typing. */
    typed() {
      marked = 0
      error = null
    },
    /** Leaves a command that is asking for something, as when the field loses the focus. */
    cancel() {
      left++
      if (!step) return
      reset()
      field.set('')
    },
    /** Handles a key pressed in the field; false when it is not the palette's to handle. */
    keydown(event: KeyboardEvent): boolean {
      if (!active) return false
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault()
        marked = moveMark(marked, options.length, event.key)
        return true
      }
      if (event.key === 'Escape') {
        if (!step) return false
        event.preventDefault()
        // An answer being run is not taken back: stepping back now would let it finish in a step it no longer belongs to.
        if (busy) return true
        const before = answered.pop()
        if (before) {
          error = null
          ask(before.step, before.typed)
        } else {
          reset()
          field.set(`>${filterBefore}`)
        }
        return true
      }
      if (event.key === 'Enter') {
        event.preventDefault()
        if (step?.kind === 'text') {
          const submit = step.submit
          void settle(() => submit(field.value))
        } else {
          options[marked]?.choose()
        }
        return true
      }
      return false
    },
  }
}
