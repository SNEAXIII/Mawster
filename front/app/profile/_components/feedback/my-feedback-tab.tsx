'use client'

import { useEffect, useState } from 'react'
import { useI18n } from '@/app/i18n'
import { formatDate } from '@/app/lib/utils'
import { Card, CardContent } from '@/components/ui/card'
import { ErrorBanner } from '@/components/error-banner'
import { FullPageSpinner } from '@/components/full-page-spinner'
import FeedbackStatusBadge from '@/components/feedback/feedback-status-badge'
import FeedbackRatingsSummary from '@/components/feedback/feedback-ratings-summary'
import { getMyFeedback, type Feedback } from '@/app/services/feedback'

/** The Account's own Feedback, newest first, with what became of each. */
export function MyFeedbackTab() {
  const { t, locale } = useI18n()
  const [items, setItems] = useState<Feedback[] | null>(null)
  const [error, setError] = useState('')
  const f = t.feedback

  useEffect(() => {
    getMyFeedback()
      .then(setItems)
      .catch(() => setError(f.errors.generic))
  }, [f.errors.generic])

  if (error) return <ErrorBanner message={error} />
  if (items === null) return <FullPageSpinner />
  if (items.length === 0) {
    return (
      <p
        className='text-sm text-muted-foreground'
        data-cy='my-feedback-empty'
      >
        {f.mine.empty}
      </p>
    )
  }

  return (
    <div className='flex flex-col gap-3'>
      {items.map((item) => (
        <Card
          key={item.id}
          data-cy='my-feedback-item'
        >
          <CardContent className='flex flex-col gap-2 p-4'>
            <div className='flex flex-wrap items-center gap-2 text-sm'>
              <span className='font-medium'>{f.topics[item.topic]}</span>
              {item.area && <span className='text-muted-foreground'>· {f.areas[item.area]}</span>}
              {item.season_number !== null && (
                <span className='text-muted-foreground'>· S{item.season_number}</span>
              )}
              <span className='ml-auto text-xs text-muted-foreground'>
                {formatDate(item.created_at, locale, 'medium')}
              </span>
              <FeedbackStatusBadge status={item.status} />
            </div>
            <FeedbackRatingsSummary ratings={item} />
            {item.body && (
              <p className='line-clamp-3 whitespace-pre-line text-sm text-muted-foreground'>
                {item.body}
              </p>
            )}
          </CardContent>
        </Card>
      ))}
    </div>
  )
}
