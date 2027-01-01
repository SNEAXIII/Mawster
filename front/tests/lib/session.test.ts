import { beforeEach, describe, expect, it, vi } from 'vitest'
import { NextRequest } from 'next/server'
import { GET, POST } from '@/app/api/back/[...path]/route'
import { finishSignIn, safeCallbackUrl } from '@/app/lib/oauth'
import { roleOf } from '@/app/lib/session-cookie'

const LEGACY = '__Secure-authjs.session-token'
// Written by next-auth 5 with the secret `secret`, holding `backendRefreshToken: 'old-refresh'`.
const LEGACY_VALUE =
  'eyJhbGciOiJkaXIiLCJlbmMiOiJBMjU2Q0JDLUhTNTEyIiwia2lkIjoiN0UzWUlHQXhSdG42ZGpUR3kxVWpackZ2WEVMSEt6TTl2ZldsMG5RNGI4OEVzbnJtbVgwZ3JOMFZLaXM3RzNmamdCNjI2VFhtX2xFdEJHMU4wRTdYeWcifQ..DVVk122kXWBtMGSvAtiToA.iQfCXzB4asx0R1K5hbn_caL4BQA3MdjZuV8hiDkkPkcH2cHMHNrcDgDGb2ddJynOV0ksLxOh16XUOO4OzrdhZ3t3bVWQ7nzzyVFrUbyB7Zjj3zG2AprxuvwpoIrKJEfz9Lgpfape-7hT57Rh6qEXavQNHgWdmEZNGT3JT_SqbX8.mBr2XRXReoY54CVSXFnSTCieKPpyqh9N4vp2HWMXjOc'
const PAIR = ['mawster_access=a2; HttpOnly; Path=/', 'mawster_refresh=r2; HttpOnly; Path=/']
const backend = vi.fn<typeof fetch>()

const answer = (status: number, setCookies: string[] = []) =>
  new Response('{}', { status, headers: setCookies.map((cookie) => ['Set-Cookie', cookie]) })

const call = (handler: typeof GET, path: string, cookie = '') =>
  handler(
    new NextRequest(`https://mawster.test/api/back/${path}`, {
      method: handler === POST ? 'POST' : 'GET',
      headers: { cookie },
    }),
    { params: Promise.resolve({ path: path.split('/') }) }
  )

/** What the backend received, as `path credentials`. */
const sent = () =>
  backend.mock.calls.map(([url, init]) => {
    const headers = new Headers(init?.headers)
    const credentials = headers.get('Authorization') ?? headers.get('Cookie')
    return `${new URL(url as string).pathname} ${credentials}`
  })

beforeEach(() => {
  backend.mockReset()
  vi.stubGlobal('fetch', backend)
  vi.stubEnv('NEXTAUTH_SECRET', 'secret')
})

describe('API proxy', () => {
  it('passes the access cookie on, and nothing else', async () => {
    backend.mockResolvedValueOnce(answer(200))
    const res = await call(GET, 'me', 'mawster_access=a1; mawster_refresh=r1; theme=dark')
    expect(res.status).toBe(200)
    expect(sent()).toEqual(['/me Bearer a1'])
  })

  it('refuses a visitor without calling the backend, except on a public path', async () => {
    expect((await call(GET, 'me')).status).toBe(401)
    expect(backend).not.toHaveBeenCalled()

    backend.mockResolvedValueOnce(answer(200, PAIR))
    const res = await call(POST, 'auth/discord')
    expect(res.headers.getSetCookie()).toEqual(PAIR)
  })

  it.each([
    ['gone', 'mawster_refresh=r1', []],
    ['refused', 'mawster_access=a1; mawster_refresh=r1', [answer(401)]],
  ])('renews an access token that is %s, then replays the call', async (_, cookie, before) => {
    for (const res of before) backend.mockResolvedValueOnce(res)
    backend.mockResolvedValueOnce(answer(200, PAIR)).mockResolvedValueOnce(answer(200))
    const res = await call(GET, 'me', cookie)
    expect(res.status).toBe(200)
    expect(sent().slice(-2)).toEqual(['/auth/refresh mawster_refresh=r1', '/me Bearer a2'])
    expect(res.headers.getSetCookie()).toEqual(PAIR)
  })

  it('drops the cookies of a refused session, keeps them when the API is down', async () => {
    backend.mockResolvedValueOnce(answer(401))
    const refused = await call(GET, 'me', 'mawster_refresh=r1')
    expect(refused.status).toBe(401)
    expect(refused.cookies.get('mawster_refresh')?.value).toBe('')

    vi.spyOn(console, 'error').mockImplementation(() => {})
    backend.mockResolvedValueOnce(answer(503))
    const down = await call(GET, 'me', 'mawster_refresh=r1')
    expect(down.status).toBe(502)
    expect(down.headers.getSetCookie()).toEqual([])
  })

  it('carries a NextAuth session over, then deletes its cookie', async () => {
    backend.mockResolvedValueOnce(answer(200, PAIR)).mockResolvedValueOnce(answer(200))

    const chunks = `${LEGACY}.1=${LEGACY_VALUE.slice(200)}; ${LEGACY}.0=${LEGACY_VALUE.slice(0, 200)}`
    const res = await call(GET, 'me', chunks)

    expect(res.status).toBe(200)
    expect(sent()[0]).toBe('/auth/refresh mawster_refresh=old-refresh')
    const cookies = res.headers.getSetCookie()
    expect(cookies).toEqual(expect.arrayContaining(PAIR))
    for (const name of [`${LEGACY}.0`, `${LEGACY}.1`]) {
      const dropped = cookies.find((cookie) => cookie.startsWith(`${name}=`))
      expect(dropped).toMatch(/Max-Age=0/)
      expect(dropped).toMatch(/Secure/)
    }
  })
})

describe('NextAuth cookie it cannot trust', () => {
  it.each([
    ['forged', `${LEGACY_VALUE.slice(0, -4)}AAAA`, 'secret'],
    ['of another secret', LEGACY_VALUE, 'other'],
    ['garbage', 'garbage', 'secret'],
  ])('%s: signed out, the cookie dropped', async (_, value, secret) => {
    vi.stubEnv('NEXTAUTH_SECRET', secret)
    const res = await call(GET, 'me', `${LEGACY}=${value}`)
    expect(res.status).toBe(401)
    expect(backend).not.toHaveBeenCalled()
    expect(res.headers.getSetCookie().join()).toContain(`${LEGACY}=; Path=/; Max-Age=0; Secure`)
  })
})

describe('OAuth answer', () => {
  const stubStorage = (state: string) => {
    const store = new Map([['oauth_state', JSON.stringify({ state, callbackUrl: '/game/war' })]])
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      removeItem: (key: string) => store.delete(key),
    })
  }
  const params = new URLSearchParams({ code: 'c', state: 's' })

  it('exchanges the code once, then goes back to the page', async () => {
    stubStorage('s')
    backend.mockResolvedValueOnce(answer(200))
    expect(await finishSignIn('discord', params)).toBe('/game/war')
    expect(await finishSignIn('discord', params)).toBe('/login?error=GENERIC')
    expect(backend).toHaveBeenCalledTimes(1)
  })

  it('refuses a state it did not issue', async () => {
    stubStorage('other')
    expect(await finishSignIn('discord', params)).toBe('/login?error=GENERIC')
    expect(backend).not.toHaveBeenCalled()
  })

  it('hands the error code of the API to the login page', async () => {
    stubStorage('s')
    const body = { message: { code: 'ACCOUNT_UNAVAILABLE', message: '' } }
    backend.mockResolvedValueOnce(Response.json(body, { status: 409 }))
    expect(await finishSignIn('discord', params)).toBe('/login?error=ACCOUNT_UNAVAILABLE')
  })
})

describe('helpers', () => {
  it.each(['https://evil.test', '//evil.test', '/\\evil.test', '/\t/evil.test', 'x', '', null])(
    '%j is no callback',
    (url) => expect(safeCallbackUrl(url)).toBe('/')
  )
  it('keeps a path of the site', () => {
    expect(safeCallbackUrl('/game/war?tab=map')).toBe('/game/war?tab=map')
  })

  it('reads the role, null on garbage', () => {
    const payload = Buffer.from(JSON.stringify({ role: 'admin' })).toString('base64url')
    expect(roleOf(`h.${payload}.s`)).toBe('admin')
    expect(roleOf('garbage')).toBeNull()
  })
})
