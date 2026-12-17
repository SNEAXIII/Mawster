const KEY_PREFIX = 'mawster.feedbackPrompt.checked.'

/** Local calendar day, so a check holds until midnight. */
function today(): string {
  return new Date().toLocaleDateString('en-CA')
}

/** True once this Account's Feedback Prompt was already checked today in this browser. */
export function checkedToday(userId: string): boolean {
  try {
    return localStorage.getItem(KEY_PREFIX + userId) === today()
  } catch {
    return false
  }
}

export function markCheckedToday(userId: string): void {
  try {
    localStorage.setItem(KEY_PREFIX + userId, today())
  } catch {
    // Storage unavailable (private browsing): the API is simply asked again next load.
  }
}
