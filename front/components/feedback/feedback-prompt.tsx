'use client'

import { useEffect, useState } from 'react'
import { useSession } from 'next-auth/react'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  declineFeedbackPrompt,
  getFeedbackPrompt,
  markFeedbackPromptShown,
  type FeedbackPrompt as Prompt,
} from '@/app/services/feedback'
import FeedbackForm from './feedback-form'
import { checkedToday, markCheckedToday } from './feedback-prompt-check'

/** Asks a signed-in Account for Feedback when a Feedback Prompt is due, checking once a day. */
export default function FeedbackPrompt() {
  const { t } = useI18n()
  const { data: session } = useSession()
  const userId = session?.user && !session.error ? session.user.id : null
  const [prompt, setPrompt] = useState<Prompt | null>(null)

  useEffect(() => {
    if (userId === null || checkedToday(userId)) return
    let cancelled = false
    getFeedbackPrompt()
      .then(async (due) => {
        markCheckedToday(userId)
        if (cancelled || due === null) return
        await markFeedbackPromptShown(due)
        if (!cancelled) setPrompt(due)
      })
      // A prompt that fails to load is simply not shown.
      .catch(() => undefined)
    return () => {
      cancelled = true
    }
  }, [userId])

  if (prompt === null) return null
  const p = t.feedback.prompt
  const isSeason = prompt.kind === 'season_end'
  const texts = {
    season_end: {
      title: p.seasonTitle.replace('{number}', String(prompt.season_number)),
      description: p.seasonDescription.replace('{count}', String(prompt.seasons_played)),
    },
    onboarding_arrived: { title: p.arrivedTitle, description: p.arrivedDescription },
    onboarding_stuck: { title: p.stuckTitle, description: p.stuckDescription },
  }
  const { title, description } = texts[prompt.kind]

  const decline = () => {
    void declineFeedbackPrompt(prompt).catch(() => undefined)
    setPrompt(null)
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && setPrompt(null)}
    >
      <DialogContent data-cy='feedback-prompt'>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <FeedbackForm
          prefill={{
            topic: isSeason ? 'season_end' : 'onboarding',
            seasonId: prompt.season_id ?? undefined,
          }}
          lockedTopic
          onSent={() => setPrompt(null)}
          actions={
            <Button
              variant='outline'
              onClick={decline}
              data-cy='feedback-prompt-decline'
            >
              {isSeason ? p.declineSeason : p.decline}
            </Button>
          }
        />
      </DialogContent>
    </Dialog>
  )
}
