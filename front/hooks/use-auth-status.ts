'use client'

import { useSession } from '@/app/contexts/session-context'

export function useAuthStatus() {
  const { user, status } = useSession()
  return {
    isAuthenticated: status === 'authenticated',
    isLoading: status === 'loading',
    userName: user?.login ?? null,
  }
}
