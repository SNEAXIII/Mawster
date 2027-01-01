'use client'

import { redirect, usePathname } from 'next/navigation'
import { useSession } from '@/app/contexts/session-context'

/** `useSession` for a page that needs one: a signed-out visitor goes to the login page. */
export function useRequiredSession() {
  const pathname = usePathname()
  const session = useSession()
  if (session.status === 'unauthenticated') {
    redirect(`/login?callbackUrl=${encodeURIComponent(pathname)}`)
  }
  return session
}
