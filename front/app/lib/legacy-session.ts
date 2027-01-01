import { createDecipheriv, createHmac, hkdfSync, timingSafeEqual } from 'node:crypto'
import type { NextRequest, NextResponse } from 'next/server'

// shortcut: only carries over sessions opened before apirs; delete this file and its callers 30 days
// after the switch, when the last NextAuth cookie has expired.
const NAMES = ['__Secure-authjs.session-token', 'authjs.session-token']

/** Auth.js splits a long cookie into `<name>.0`, `<name>.1`… */
function legacyCookies(req: NextRequest): string[] {
  return req.cookies
    .getAll()
    .map((cookie) => cookie.name)
    .filter((name) => NAMES.some((base) => name === base || name.startsWith(`${base}.`)))
}

export function hasLegacySession(req: NextRequest): boolean {
  return legacyCookies(req).length > 0
}

/** The refresh token a NextAuth cookie holds: apirs takes it, as long as both APIs share their secret. */
export function legacyRefreshToken(req: NextRequest): string | undefined {
  const secret = process.env.NEXTAUTH_SECRET
  const names = legacyCookies(req)
  const base = NAMES.find((name) => names[0]?.startsWith(name))
  if (!secret || !base) return undefined
  const chunk = (name: string) => Number(name.slice(base.length + 1))
  const value = names
    .filter((name) => name.startsWith(base))
    .sort((a, b) => chunk(a) - chunk(b))
    .map((name) => req.cookies.get(name)?.value)
    .join('')
  try {
    return decrypt(value, secret, base).backendRefreshToken
  } catch {
    return undefined
  }
}

/** Auth.js' cookie: a JWE, `dir` + A256CBC-HS512 (RFC 7518 §5.2), its key derived from the secret. */
function decrypt(jwe: string, secret: string, salt: string): { backendRefreshToken?: string } {
  const info = `Auth.js Generated Encryption Key (${salt})`
  const key = Buffer.from(hkdfSync('sha256', secret, salt, info, 64))
  const [header, , ...parts] = jwe.split('.')
  const [iv, ciphertext, tag] = parts.map((part) => Buffer.from(part, 'base64url'))

  const headerBits = Buffer.alloc(8)
  headerBits.writeBigUInt64BE(BigInt(header.length * 8))
  const mac = createHmac('sha512', key.subarray(0, 32))
    .update(header)
    .update(iv)
    .update(ciphertext)
    .update(headerBits)
    .digest()
  if (!timingSafeEqual(mac.subarray(0, 32), tag)) throw new Error('Forged session cookie')

  const decipher = createDecipheriv('aes-256-cbc', key.subarray(32), iv)
  return JSON.parse(Buffer.concat([decipher.update(ciphertext), decipher.final()]).toString())
}

/** Once traded or refused: left behind, it would sign the player back in after a sign-out. */
export function dropLegacySession(req: NextRequest, res: NextResponse) {
  for (const name of legacyCookies(req)) {
    // Browsers ignore a `__Secure-` cookie, even to delete it, without `Secure`. Appended by hand:
    // `res.cookies.set` would wipe the Set-Cookie headers relayed from the API.
    const secure = name.startsWith('__Secure-') ? '; Secure' : ''
    res.headers.append('Set-Cookie', `${name}=; Path=/; Max-Age=0${secure}`)
  }
}
