import { api, jsonBody, jsonHeaders, PROXY } from './utils'

export type OAuthProviderName = 'discord' | 'google'

export interface SessionUser {
  login: string
  role: string
  created_at: string
}

interface ProvidersResponse {
  providers: { name: string; authorize_url: string }[]
}

export function getSessionUser() {
  return api<SessionUser>('/auth/session', 'Failed to load the session')
}

export function getProviders() {
  return api<ProvidersResponse>('/auth/providers', 'Failed to load the sign-in providers')
}

export function logout() {
  return api<void>('/auth/logout', 'Failed to sign out', jsonBody('POST'))
}

/** Null once signed in, else the error code the login page translates. */
export async function exchangeCode(provider: string, code: string): Promise<string | null> {
  const res = await fetch(`${PROXY}/auth/${encodeURIComponent(provider)}`, {
    headers: jsonHeaders,
    ...jsonBody('POST', { code }),
  })
  if (res.ok) return null
  const data = await res.json().catch(() => ({}))
  return data?.message?.code ?? 'GENERIC'
}
