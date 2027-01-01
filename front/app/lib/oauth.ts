import { exchangeCode, getProviders, type OAuthProviderName } from '@/app/services/auth'

const STATE_KEY = 'oauth_state'

/** A path of this site, or `/`: a `callbackUrl` comes from the URL, so anyone can forge it. */
export function safeCallbackUrl(callbackUrl: string | null): string {
  return callbackUrl && /^\/(?![/\\])[^\s\\]*$/.test(callbackUrl) ? callbackUrl : '/'
}

/** Sends the browser to the provider; it comes back on /login/callback/<provider>. */
export async function startSignIn(name: OAuthProviderName, callbackUrl: string | null) {
  const { providers } = await getProviders()
  const provider = providers.find((candidate) => candidate.name === name)
  if (!provider) throw new Error(`${name} sign-in is not enabled`)

  // Not randomUUID: it is missing over plain HTTP, such as a phone on the LAN.
  const state = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) =>
    byte.toString(16).padStart(2, '0')
  ).join('')
  localStorage.setItem(
    STATE_KEY,
    JSON.stringify({ state, callbackUrl: safeCallbackUrl(callbackUrl) })
  )

  const url = new URL(provider.authorize_url)
  url.searchParams.set('state', state)
  window.location.assign(url)
}

/** Trades the provider's answer for a session; returns where to go next. */
export async function finishSignIn(provider: string, answer: URLSearchParams): Promise<string> {
  const stored = JSON.parse(localStorage.getItem(STATE_KEY) ?? 'null')
  localStorage.removeItem(STATE_KEY)

  const code = answer.get('code')
  // A state we did not issue means someone else's sign-in is being pushed onto this browser.
  if (!code || !stored?.state || stored.state !== answer.get('state')) {
    return '/login?error=GENERIC'
  }
  const error = await exchangeCode(provider, code)
  return error ? `/login?error=${encodeURIComponent(error)}` : safeCallbackUrl(stored.callbackUrl)
}
