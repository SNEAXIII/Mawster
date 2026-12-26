'use client'

import { SessionProvider, useSession } from 'next-auth/react'
import { ThemeProvider } from 'next-themes'
import { I18nProvider } from '@/app/i18n'
import { AllianceProvider } from '@/app/contexts/alliance-context'
import { SeasonProvider } from '@/app/contexts/season-context'
import { GameAccountsProvider } from '@/app/contexts/game-accounts-context'
import { signOutAndRedirect } from '@/app/lib/sign-out'
import VersionWatcher from '@/components/version-watcher'
import LanguagePickerDialog from '@/components/language-picker-dialog'
import { useEffect } from 'react'
import { restoreStoredLook } from '@/app/lib/look'
import { FeedbackDialogProvider } from '@/components/feedback/feedback-dialog-provider'
import FeedbackPrompt from '@/components/feedback/feedback-prompt'

function SessionWatcher() {
  const { data: session } = useSession()

  useEffect(() => {
    if (session?.error === 'TokenExpiredError') {
      void signOutAndRedirect('/login')
    }
  }, [session?.error])

  return null
}

export function Providers({ children }: Readonly<{ children: React.ReactNode }>) {
  useEffect(restoreStoredLook, [])

  return (
    <ThemeProvider
      attribute='class'
      defaultTheme='dark'
      disableTransitionOnChange
    >
      <SessionProvider
        refetchInterval={45 * 60}
        refetchOnWindowFocus={true}
      >
        <SessionWatcher />
        <I18nProvider>
          <VersionWatcher />
          <LanguagePickerDialog />
          <FeedbackDialogProvider>
            <FeedbackPrompt />
            <AllianceProvider>
              <GameAccountsProvider>
                <SeasonProvider>{children}</SeasonProvider>
              </GameAccountsProvider>
            </AllianceProvider>
          </FeedbackDialogProvider>
        </I18nProvider>
      </SessionProvider>
    </ThemeProvider>
  )
}
