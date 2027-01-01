import { type NextRequest, NextResponse } from 'next/server'
import { getServerApiUrl } from '@/app/lib/serverApiUrl'
import { dropLegacySession, legacyRefreshToken } from '@/app/lib/legacy-session'
import { ACCESS_COOKIE, REFRESH_COOKIE, renewSession } from '@/app/lib/session-cookie'

/**
 * Catch-all proxy: every request to /api/back/<path> is forwarded server-side to the API with the
 * session cookie. An expired access token is renewed on the way, out of the page's sight.
 */

/**
 * Backend paths that answer without a session. Everything else is refused here
 * rather than reaching the API unauthenticated: the proxy is what decides a
 * request may travel without a token, so the list lives in one place.
 */
const PUBLIC_PATHS = new Set([
  'stats/public',
  'catalog/champions',
  'catalog/seasons',
  'auth/providers',
  'auth/discord',
  'auth/google',
  'auth/logout',
])

async function proxy(req: NextRequest, { params }: { params: Promise<{ path: string[] }> }) {
  const backendPath = (await params).path.join('/')
  const body = await readBody(req)

  try {
    if (PUBLIC_PATHS.has(backendPath)) return await relay(await send(req, backendPath, body))
    return await withSession(req, (access) => send(req, backendPath, body, access))
  } catch (error) {
    console.error(`[proxy] ${req.method} /${backendPath} →`, error)
    return NextResponse.json({ message: 'Internal proxy error' }, { status: 502 })
  }
}

async function withSession(req: NextRequest, call: (access: string) => Promise<Response>) {
  const access = req.cookies.get(ACCESS_COOKIE)?.value
  if (access) {
    const res = await call(access)
    if (res.status !== 401) return relay(res)
  }

  const refresh = req.cookies.get(REFRESH_COOKIE)?.value ?? legacyRefreshToken(req)
  const renewed = refresh ? await renewSession(refresh) : null
  if (!renewed) return signedOut(req)
  const res = await call(renewed.access)
  if (res.status === 401) return signedOut(req)

  const out = await relay(res, renewed.setCookies)
  dropLegacySession(req, out)
  return out
}

/** Drops the dead cookies: kept, they would make the route guard believe in the session. */
function signedOut(req: NextRequest) {
  const res = NextResponse.json({ message: 'Unauthenticated' }, { status: 401 })
  res.cookies.delete(ACCESS_COOKIE)
  res.cookies.delete(REFRESH_COOKIE)
  dropLegacySession(req, res)
  return res
}

// Read the body as raw bytes, never as text: req.text() decodes as UTF-8, which
// replaces every byte that isn't valid UTF-8 with U+FFFD. That silently destroys
// any binary upload (a screenshot's PNG bytes) while leaving JSON untouched, so
// the corruption only shows up far downstream.
async function readBody(req: NextRequest): Promise<ArrayBuffer | undefined> {
  if (['GET', 'HEAD'].includes(req.method)) return undefined
  try {
    const raw = await req.arrayBuffer()
    return raw.byteLength > 0 ? raw : undefined
  } catch {
    return undefined
  }
}

function send(req: NextRequest, backendPath: string, body?: ArrayBuffer, access?: string) {
  const headers: Record<string, string> = {}
  if (access) headers.Authorization = `Bearer ${access}`
  const contentType = req.headers.get('content-type')
  if (contentType) headers['Content-Type'] = contentType

  const { search } = new URL(req.url)
  return fetch(`${getServerApiUrl()}/${backendPath}${search}`, {
    method: req.method,
    headers,
    body,
  })
}

async function relay(res: Response, setCookies: string[] = []) {
  // Raw bytes here too, for the same reason as readBody.
  const data = res.status === 204 ? null : await res.arrayBuffer()
  const out = new NextResponse(data?.byteLength ? data : null, { status: res.status })
  if (res.status !== 204) {
    out.headers.set('Content-Type', res.headers.get('content-type') ?? 'application/json')
  }
  for (const cookie of [...setCookies, ...res.headers.getSetCookie()]) {
    out.headers.append('Set-Cookie', cookie)
  }
  return out
}

export const GET = proxy
export const POST = proxy
export const PUT = proxy
export const PATCH = proxy
export const DELETE = proxy
