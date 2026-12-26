'use client'

import { MessageSquare } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { useFeedbackDialog } from './feedback-dialog-provider'
import type { FeedbackPrefill } from './use-feedback-form'

interface FeedbackReportLinkProps {
  prefill: FeedbackPrefill
  label?: string
  className?: string
}

/** A discreet link opening the Feedback dialog, prefilled for a bug report. */
export default function FeedbackReportLink({
  prefill,
  label,
  className,
}: Readonly<FeedbackReportLinkProps>) {
  const { t } = useI18n()
  const { openFeedback } = useFeedbackDialog()

  return (
    <button
      type='button'
      onClick={() => openFeedback(prefill)}
      data-cy='feedback-report-link'
      className={cn(
        'inline-flex shrink-0 items-center gap-1 text-xs underline-offset-2 hover:underline',
        className
      )}
    >
      <MessageSquare className='size-3.5' />
      {label ?? t.feedback.reportLink}
    </button>
  )
}
