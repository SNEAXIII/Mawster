const KEY = 'mawster.feedbackPrompt.checkedOn'

/** Local calendar day, so a check holds until midnight. */
function today(): string {
  return new Date().toLocaleDateString('en-CA')
}

/** True once the Feedback Prompt was already checked today in this browser. */
export function checkedToday(): boolean {
  try {
    return localStorage.getItem(KEY) === today()
  } catch {
    return false
  }
}

export function markCheckedToday(): void {
  try {
    localStorage.setItem(KEY, today())
  } catch {
    // Storage unavailable (private browsing): the API is simply asked again next load.
  }
}
