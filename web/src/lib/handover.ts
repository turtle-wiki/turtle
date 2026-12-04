/*
 * Handing a deactivated Member's Personal Area over to another Area: the
 * Areas it can go to, and what the Workspace Admin is asked before it goes.
 */
import type { Question } from './confirm.svelte'
import { areaName } from './areaName'
import { t } from './i18n.svelte'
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
    title: t('handover.question_title', { member: memberName, area: areaName(area) }),
    message: t('handover.question_message', { member: memberName, area: areaName(area) }),
    action: t('handover.question_action'),
  }
}
