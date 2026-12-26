'use client'

import { createContext, useCallback, useContext, useMemo, useState } from 'react'
import { useI18n } from '@/app/i18n'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import FeedbackForm from './feedback-form'
import type { FeedbackPrefill } from './use-feedback-form'

interface FeedbackDialogContextValue {
  openFeedback: (prefill?: FeedbackPrefill) => void
}

const FeedbackDialogContext = createContext<FeedbackDialogContextValue | null>(null)

/** Hosts the one Feedback dialog every entry point opens, prefilled. */
export function FeedbackDialogProvider({ children }: Readonly<{ children: React.ReactNode }>) {
  const { t } = useI18n()
  const [prefill, setPrefill] = useState<FeedbackPrefill | null>(null)
  // Bumped on each opening so the form starts empty every time.
  const [openings, setOpenings] = useState(0)

  const openFeedback = useCallback((next: FeedbackPrefill = {}) => {
    setPrefill(next)
    setOpenings((n) => n + 1)
  }, [])
  const value = useMemo(() => ({ openFeedback }), [openFeedback])

  return (
    <FeedbackDialogContext.Provider value={value}>
      {children}
      <Dialog
        open={prefill !== null}
        onOpenChange={(open) => !open && setPrefill(null)}
      >
        <DialogContent data-cy='feedback-dialog'>
          <DialogHeader>
            <DialogTitle>{t.feedback.title}</DialogTitle>
            <DialogDescription>{t.feedback.description}</DialogDescription>
          </DialogHeader>
          {prefill !== null && (
            <FeedbackForm
              key={openings}
              prefill={prefill}
              onSent={() => setPrefill(null)}
              onLeave={() => setPrefill(null)}
            />
          )}
        </DialogContent>
      </Dialog>
    </FeedbackDialogContext.Provider>
  )
}

export function useFeedbackDialog(): FeedbackDialogContextValue {
  const context = useContext(FeedbackDialogContext)
  if (context === null)
    throw new Error('useFeedbackDialog must be used inside FeedbackDialogProvider')
  return context
}
