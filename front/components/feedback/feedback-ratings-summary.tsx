'use client'

import { Star } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { RATING_CRITERIA, type FeedbackRatings } from '@/app/services/feedback'

/** The criteria a Feedback rated, as "Speed 4★", skipping the unrated ones. */
export default function FeedbackRatingsSummary({
  ratings,
}: Readonly<{ ratings: FeedbackRatings }>) {
  const { t } = useI18n()
  const rated = RATING_CRITERIA.filter((criterion) => ratings[criterion] != null)
  if (rated.length === 0) return null

  return (
    <span className='inline-flex flex-wrap gap-x-3 text-xs text-muted-foreground'>
      {rated.map((criterion) => (
        <span
          key={criterion}
          className='inline-flex items-center gap-0.5'
        >
          {t.feedback.criteria[criterion]} {ratings[criterion]}
          <Star className='size-3 fill-amber-400 text-amber-400' />
        </span>
      ))}
    </span>
  )
}
