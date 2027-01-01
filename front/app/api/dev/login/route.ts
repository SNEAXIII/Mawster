import { type NextRequest, NextResponse } from 'next/server'
import { isServerDev } from '@/app/lib/dev-mode'
import { getServerApiUrl } from '@/app/lib/serverApiUrl'

/** Dev-only: signs in as `{ user_id }` by passing on the session cookies of the API's dev login. */
export async function POST(req: NextRequest) {
  if (!isServerDev()) {
    return NextResponse.json({ message: 'Not found' }, { status: 404 })
  }

  try {
    const backendRes = await fetch(`${getServerApiUrl()}/dev/login`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: await req.text(),
    })
    if (!backendRes.ok) {
      return NextResponse.json({ message: 'Login failed' }, { status: 401 })
    }

    const res = NextResponse.json({ ok: true })
    for (const cookie of backendRes.headers.getSetCookie()) {
      res.headers.append('Set-Cookie', cookie)
    }
    return res
  } catch (error) {
    console.error('[dev/login] Error:', error)
    return NextResponse.json({ message: 'Internal error' }, { status: 500 })
  }
}
