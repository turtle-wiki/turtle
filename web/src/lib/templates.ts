/*
 * Templates: Pages a new Page can start from (list_templates), and marking a
 * Page as one (set_template).
 */
import { call } from './ops'
import type { OfferedTemplate, Page, TemplateFor } from './operations.gen'

/**
 * The Templates a new Page in an Area can start from. None when they cannot
 * be listed, so that a Page can still be created, empty.
 */
export async function templatesFor(areaId: string): Promise<OfferedTemplate[]> {
  try {
    return (await call('list_templates', { area_id: areaId })).templates
  } catch {
    return []
  }
}

/** Makes a Page a Template for its Area or the whole Workspace, or, with null, stops it being one. */
export function setTemplate(pageId: string, template: TemplateFor | null): Promise<Page> {
  return call('set_template', { page_id: pageId, template })
}

/** The Templates offered, the Area's own and those of the whole Workspace apart, each in the order given. */
export function groupTemplates(templates: OfferedTemplate[]): { area: OfferedTemplate[]; workspace: OfferedTemplate[] } {
  return {
    area: templates.filter(template => template.template === 'area'),
    workspace: templates.filter(template => template.template === 'workspace'),
  }
}
