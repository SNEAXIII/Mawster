'use client'

import { useI18n } from '@/app/i18n'
import { Badge } from '@/components/ui/badge'
import type { FeedbackStatus } from '@/app/services/feedback'

const VARIANT: Record<FeedbackStatus, 'default' | 'secondary' | 'outline'> = {
  sent: 'outline',
  read: 'secondary',
  handled: 'default',
}

export default function FeedbackStatusBadge({ status }: Readonly<{ status: FeedbackStatus }>) {
  const { t } = useI18n()
  return (
    <Badge
      variant={VARIANT[status]}
      data-cy={`feedback-status-${status}`}
    >
      {t.feedback.statuses[status]}
    </Badge>
  )
}
