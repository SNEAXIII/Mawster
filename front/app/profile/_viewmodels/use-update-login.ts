'use client'

import { useRouter } from 'next/navigation'
import { useSession } from '@/app/contexts/session-context'
import { updateLogin } from '@/app/services/users'

export function useUpdateLogin() {
  const router = useRouter()
  const { refresh } = useSession()

  return async (login: string) => {
    await updateLogin(login)
    // A router refresh alone would keep the old name wherever the session is shown.
    await refresh()
    router.refresh()
  }
}
