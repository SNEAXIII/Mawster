'use client'

import { useState } from 'react'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import {
  sendFeedback,
  TOPICS_WITH_AREA,
  type FeedbackRatings,
  type FeedbackArea,
  type FeedbackTopic,
} from '@/app/services/feedback'

export interface FeedbackPrefill {
  topic?: FeedbackTopic
  area?: FeedbackArea
  seasonId?: string
  visionImportId?: string
}

/** `rated`: a Feedback Prompt, where the criteria ratings can replace the message. */
export function useFeedbackForm(prefill: FeedbackPrefill, rated: boolean, onSent: () => void) {
  const { t } = useI18n()
  const [topic, setTopic] = useState<FeedbackTopic | undefined>(prefill.topic)
  const [area, setArea] = useState<FeedbackArea | undefined>(prefill.area)
  const [body, setBody] = useState('')
  const [ratings, setRatings] = useState<FeedbackRatings>({})
  const [error, setError] = useState('')
  const [sending, setSending] = useState(false)

  const needsArea = topic !== undefined && TOPICS_WITH_AREA.includes(topic)
  const hasRating = Object.values(ratings).some((value) => value != null)
  const hasContent = body.trim() !== '' || (rated && hasRating)
  const canSubmit = !sending && topic !== undefined && hasContent && (!needsArea || !!area)

  const changeTopic = (next: FeedbackTopic) => {
    setTopic(next)
    if (!TOPICS_WITH_AREA.includes(next)) setArea(undefined)
  }

  const submit = async () => {
    if (!canSubmit || topic === undefined) return
    setSending(true)
    setError('')
    try {
      await sendFeedback({
        topic,
        area: needsArea ? area : null,
        body: body.trim() || null,
        ...(rated ? ratings : {}),
        season_id: prefill.seasonId ?? null,
        vision_import_id: prefill.visionImportId ?? null,
      })
      toast.success(t.feedback.sent)
      onSent()
    } catch (e) {
      const status = (e as { status?: number }).status
      const errors = t.feedback.errors
      const byStatus: Record<number, string> = { 403: errors.muted, 429: errors.dailyLimit }
      setError((status !== undefined && byStatus[status]) || errors.generic)
    } finally {
      setSending(false)
    }
  }

  return {
    topic,
    area,
    body,
    ratings,
    error,
    needsArea,
    canSubmit,
    changeTopic,
    setArea,
    setBody,
    setRatings,
    submit,
  }
}
