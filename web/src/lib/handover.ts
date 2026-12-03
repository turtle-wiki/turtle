/*
 * Handing a deactivated Member's Personal Area over to another Area: the
 * Areas it can go to, and what the Workspace Admin is asked before it goes.
 */
import type { Question } from './confirm.svelte'
import type { Area } from './operations.gen'

/** The Areas a Personal Area can be handed over to: those others can be given Roles on, where the caller holds Write, by name. */
export function handoverTargets(areas: Area[]): Area[] {
  return areas
    .filter(area => !area.personal && !area.partial && area.role !== 'read')
    .sort((a, b) => a.name.localeCompare(b.name))
}

/** What to ask before handing `memberName`'s Personal Area over to `area`. */
export function handoverQuestion(memberName: string, area: Pick<Area, 'name'>): Question {
  return {
    title: `Hand over ${memberName}’s Personal Area to ${area.name}?`,
    message: `Everything in it, its Trash included, moves into a new Folder “${memberName}” at the top of ${area.name}, and whoever can read ${area.name} can read it. Their Personal Area is left empty, also if they are reactivated.`,
    action: 'Hand over',
  }
}
