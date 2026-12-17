'use client'

import { useI18n } from '@/app/i18n'
import { RATING_CRITERIA, type FeedbackRatings } from '@/app/services/feedback'
import FeedbackRating from './feedback-rating'

interface FeedbackCriteriaProps {
  ratings: FeedbackRatings
  onChange: (ratings: FeedbackRatings) => void
}

/** The Feedback Prompt's grid: one to five stars per criterion, each optional. */
export default function FeedbackCriteria({ ratings, onChange }: Readonly<FeedbackCriteriaProps>) {
  const { t } = useI18n()

  return (
    <div className='grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2'>
      {RATING_CRITERIA.map((criterion) => (
        <div
          key={criterion}
          className='contents'
        >
          <span className='text-sm'>{t.feedback.criteria[criterion]}</span>
          <FeedbackRating
            value={ratings[criterion] ?? null}
            onChange={(value) => onChange({ ...ratings, [criterion]: value })}
            label={t.feedback.criteria[criterion]}
            dataCy={`feedback-${criterion}`}
          />
        </div>
      ))}
    </div>
  )
}
