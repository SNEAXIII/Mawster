import { getServerApiUrl } from '@/app/lib/serverApiUrl'

/** The HttpOnly cookies apirs sets at sign-in. Each one expires with its token. */
export const ACCESS_COOKIE = 'mawster_access'
export const REFRESH_COOKIE = 'mawster_refresh'

/** Role claim of an access token, unverified: good enough to hide a page, the API checks the rest. */
export function roleOf(accessToken: string): string | null {
  try {
    const payload = JSON.parse(Buffer.from(accessToken.split('.')[1], 'base64url').toString())
    return payload.role ?? null
  } catch {
    return null
  }
}

export interface RenewedSession {
  access: string
  setCookies: string[]
}

/**
 * Trades the refresh token for a new pair. Null when the API refuses it: the session is over.
 * Throws when the API is down, so that a deploy does not sign anyone out.
 */
export async function renewSession(refreshToken: string): Promise<RenewedSession | null> {
  const res = await fetch(`${getServerApiUrl()}/auth/refresh`, {
    method: 'POST',
    headers: { Cookie: `${REFRESH_COOKIE}=${refreshToken}` },
  })
  if (res.status >= 500) throw new Error(`/auth/refresh answered ${res.status}`)
  if (!res.ok) return null

  const setCookies = res.headers.getSetCookie()
  const prefix = `${ACCESS_COOKIE}=`
  const access = setCookies
    .find((cookie) => cookie.startsWith(prefix))
    ?.slice(prefix.length)
    .split(';')[0]
  return access ? { access, setCookies } : null
}
