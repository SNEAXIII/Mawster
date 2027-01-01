import { NextResponse, type NextRequest } from 'next/server'
import { hasLegacySession } from '@/app/lib/legacy-session'
import { ACCESS_COOKIE, REFRESH_COOKIE, roleOf } from '@/app/lib/session-cookie'

// `/tools` is open on purpose: the tier list reads the champion catalog, which
// answers without a session, and a signed-out visitor keeps a board in their
// browser. Signing in is what turns it into a saved list, not what unlocks it.
const PUBLIC_PATHS = ['/', '/login', '/register', '/tools']
const ADMIN_PATHS = ['/admin']

function isPathMatching(path: string, paths: string[]): boolean {
  return paths.some((basePath) => path === basePath || path.startsWith(`${basePath}/`))
}

export function proxy(request: NextRequest) {
  const requestHeaders = new Headers(request.headers)

  const { pathname } = request.nextUrl
  const access = request.cookies.get(ACCESS_COOKIE)?.value
  // A refresh token is enough: the API proxy trades it on the page's first call.
  const isSignedIn = !!access || request.cookies.has(REFRESH_COOKIE) || hasLegacySession(request)

  const next = () => NextResponse.next({ request: { headers: requestHeaders } })
  const redirect = (url: string | URL) => NextResponse.redirect(new URL(url, request.url))

  // 1. Redirect authenticated users away from login/register pages
  if (isSignedIn && (pathname === '/login' || pathname === '/register')) {
    return redirect('/')
  }
  // 2. Allow public paths without authentication
  if (isPathMatching(pathname, PUBLIC_PATHS)) {
    return next()
  }
  // 3. Redirect unauthenticated users
  if (!isSignedIn) {
    const loginUrl = new URL('/login', request.url)
    loginUrl.searchParams.set('callbackUrl', pathname)
    return redirect(loginUrl)
  }
  // 4. Restrict admin paths; without an access token the role is unknown, and the page checks it
  if (
    access &&
    isPathMatching(pathname, ADMIN_PATHS) &&
    !['admin', 'super_admin'].includes(roleOf(access) ?? '')
  ) {
    return redirect('/')
  }
  // 5. For all other cases, continue
  return next()
}

export const config = {
  // https://nextjs.org/docs/app/building-your-application/routing/middleware#matcher
  matcher: [
    '/((?!api|_next/static|_next/image|manifest\\.webmanifest$|robots\\.txt$|sitemap\\.xml$|google[0-9a-f]+\\.html$|opengraph-image|.*\\.png$|.*\\.webp$|.*\\.ico$).*)',
  ],
}
