'use client'

import { useEffect, useRef } from 'react'
import { useParams } from 'next/navigation'
import { FullPageSpinner } from '@/components/full-page-spinner'
import { finishSignIn } from '@/app/lib/oauth'

export default function OAuthCallbackPage() {
  const { provider } = useParams<{ provider: string }>()
  const started = useRef(false)

  useEffect(() => {
    // The code works once: StrictMode's second run would fail and hide the first one's success.
    if (started.current) return
    started.current = true
    void finishSignIn(provider, new URLSearchParams(window.location.search))
      .catch((error) => {
        console.error('Sign-in error:', error)
        return '/login?error=GENERIC'
      })
      // A full load: the session provider and the route guard both start over with the cookies.
      .then((url) => window.location.replace(url))
  }, [provider])

  return <FullPageSpinner />
}
