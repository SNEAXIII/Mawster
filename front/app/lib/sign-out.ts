'use client'

import { logout } from '@/app/services/auth'

/**
 * Single sign-out path for the whole app.
 *
 * A full load, and the session context left alone: flipping it to unauthenticated while a guarded
 * page is mounted would let `useRequiredSession` race us to `/login?callbackUrl=…`.
 */
export async function signOutAndRedirect(redirectTo = '/') {
  try {
    await logout()
    window.location.assign(redirectTo)
  } catch (error) {
    console.error('Sign out error:', error)
  }
}
