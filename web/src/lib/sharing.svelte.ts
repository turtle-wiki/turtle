/*
 * Says when a Share Link was made, changed or revoked anywhere in the app,
 * so every list of them loads again.
 */
let changes = $state(0)

export const sharing = {
  /** Counts the changes; read it to load again after each. */
  get changes() {
    return changes
  },
  changed() {
    changes += 1
  },
}
