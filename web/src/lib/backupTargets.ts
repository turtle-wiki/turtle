/*
 * What the Backup to Git settings say about a Backup Target's last run, and
 * what saving the form sends: the token only when one was typed, so an empty
 * field keeps the one that is set.
 */
import type { MessageKey } from './i18n.svelte'
import type { BackupRun, BackupOutcome } from './operations.gen'

/** The text for each way a run can end. */
const OUTCOME_MESSAGES: Record<BackupOutcome, MessageKey> = {
  pushed: 'backup_screen.outcome_pushed',
  unchanged: 'backup_screen.outcome_unchanged',
  access_refused: 'backup_screen.outcome_access_refused',
  not_found: 'backup_screen.outcome_not_found',
  branch_moved: 'backup_screen.outcome_branch_moved',
  unreachable: 'backup_screen.outcome_unreachable',
  no_git: 'backup_screen.outcome_no_git',
  set_by_no_admin: 'backup_screen.outcome_set_by_no_admin',
  token_unreadable: 'backup_screen.outcome_token_unreadable',
  failed: 'backup_screen.outcome_failed',
}

/** Whether a run wrote what it should, or found nothing to write. */
export function worked(run: BackupRun): boolean {
  return run.outcome === 'pushed' || run.outcome === 'unchanged'
}

/** The message telling how a run went, with what fills it in. */
export function runMessage(run: BackupRun, setBy: string): { key: MessageKey; values: { commit: string; name: string } } {
  return { key: OUTCOME_MESSAGES[run.outcome], values: { commit: (run.commit ?? '').slice(0, 7), name: setBy } }
}

/** What saving the form sends: the token only when one was typed. */
export function targetToSave(address: string, branch: string, token: string): { address: string; branch?: string; access_token?: string } {
  const typedBranch = branch.trim()
  const typedToken = token.trim()
  return {
    address: address.trim(),
    ...(typedBranch === '' ? {} : { branch: typedBranch }),
    ...(typedToken === '' ? {} : { access_token: typedToken }),
  }
}
