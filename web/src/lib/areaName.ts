import { t } from './i18n.svelte'

/**
 * The name an Area is shown under. A Personal Area cannot be renamed and is
 * stored as "Personal" for everyone, so it is shown in the reader's language;
 * every other Area has the name its Admins gave it.
 */
export function areaName(area: { name: string; personal?: boolean }): string {
  return area.personal ? t('area.personal_name') : area.name
}
