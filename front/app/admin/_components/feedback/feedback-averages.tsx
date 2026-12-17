'use client'

import { useI18n } from '@/app/i18n'
import type { FeedbackRatingAverages } from '@/app/services/feedback'

const CRITERIA = [
  ['ergonomics', 'rating_ergonomics'],
  ['speed', 'rating_speed'],
  ['usefulness', 'rating_usefulness'],
] as const

/** Each criterion's mean over the filtered Feedback, e.g. to compare two Seasons. */
export default function FeedbackAverages({
  averages,
}: Readonly<{ averages: FeedbackRatingAverages }>) {
  const { t, locale } = useI18n()
  if (CRITERIA.every(([key]) => averages[key] === null)) return null

  return (
    <p
      className='text-sm text-muted-foreground'
      data-cy='admin-feedback-averages'
    >
      {t.admin.feedback.averages} :{' '}
      {CRITERIA.filter(([key]) => averages[key] !== null)
        .map(
          ([key, label]) => `${t.feedback.criteria[label]} ${averages[key]?.toLocaleString(locale)}`
        )
        .join(' · ')}
    </p>
  )
}
