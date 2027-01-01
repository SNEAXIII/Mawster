'use client'

import { ThemeProvider } from 'next-themes'
import { I18nProvider } from '@/app/i18n'
import { AllianceProvider } from '@/app/contexts/alliance-context'
import { SeasonProvider } from '@/app/contexts/season-context'
import { GameAccountsProvider } from '@/app/contexts/game-accounts-context'
import { SessionProvider } from '@/app/contexts/session-context'
import VersionWatcher from '@/components/version-watcher'
import LanguagePickerDialog from '@/components/language-picker-dialog'
import { useEffect } from 'react'
import { restoreStoredLook } from '@/app/lib/look'

export function Providers({ children }: Readonly<{ children: React.ReactNode }>) {
  useEffect(restoreStoredLook, [])

  return (
    <ThemeProvider
      attribute='class'
      defaultTheme='dark'
      disableTransitionOnChange
    >
      <SessionProvider>
        <I18nProvider>
          <VersionWatcher />
          <LanguagePickerDialog />
          <AllianceProvider>
            <GameAccountsProvider>
              <SeasonProvider>{children}</SeasonProvider>
            </GameAccountsProvider>
          </AllianceProvider>
        </I18nProvider>
      </SessionProvider>
    </ThemeProvider>
  )
}
