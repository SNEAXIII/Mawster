'use client'

import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react'
import { getSessionUser, type SessionUser } from '@/app/services/auth'

type SessionStatus = 'loading' | 'authenticated' | 'unauthenticated'

interface SessionContextValue {
  user: SessionUser | null
  status: SessionStatus
  /** Reads the profile again, after a change to it. */
  refresh: () => Promise<void>
}

const RETRY_MS = 5_000

const SessionContext = createContext<SessionContextValue>({
  user: null,
  status: 'loading',
  refresh: async () => {},
})

export function SessionProvider({ children }: Readonly<{ children: React.ReactNode }>) {
  const [user, setUser] = useState<SessionUser | null>(null)
  const [status, setStatus] = useState<SessionStatus>('loading')

  const refresh = useCallback(async () => {
    try {
      setUser(await getSessionUser())
      setStatus('authenticated')
    } catch (error) {
      // Anything but a 401 is the API being down: what we know of the session still holds.
      if ((error as { status?: number }).status !== 401) return
      setUser(null)
      setStatus('unauthenticated')
    }
  }, [])

  // First read, repeated as long as the API does not answer.
  useEffect(() => {
    if (status !== 'loading') return
    void refresh()
    const retry = setInterval(refresh, RETRY_MS)
    return () => clearInterval(retry)
  }, [status, refresh])

  // Coming back to the tab: another one may have signed out.
  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState === 'visible') void refresh()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [refresh])

  const value = useMemo(() => ({ user, status, refresh }), [user, status, refresh])
  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>
}

export function useSession() {
  return useContext(SessionContext)
}
