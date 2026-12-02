import type { Area } from './operations.gen'

/**
 * The Area someone opening the start screen is taken to: their only Area,
 * when they have no Quick Notes to start with, as a Guest or someone reading
 * a Public Turtle without an account. A Guest just invited lands where they
 * were invited this way.
 */
export function areaToStartIn(areas: Area[], who: { guest: boolean; reader: boolean }): Area | null {
  if (!who.guest && !who.reader) return null
  return areas.length === 1 ? areas[0] : null
}
