'use client'

import { useI18n } from '@/app/i18n'
import type { Season } from '@/app/services/season'
import {
  FEEDBACK_AREAS,
  FEEDBACK_STATUSES,
  FEEDBACK_TOPICS,
  type FeedbackTopic,
} from '@/app/services/feedback'
import type { FeedbackFilterValues } from '../../_viewmodels/use-admin-feedback'
import FeedbackFilterSelect from './feedback-filter-select'

const ALL_TOPICS: readonly FeedbackTopic[] = [...FEEDBACK_TOPICS, 'season_end', 'onboarding']

interface FeedbackFiltersProps {
  filters: FeedbackFilterValues
  seasons: Season[]
  onChange: (patch: Partial<FeedbackFilterValues>) => void
}

export default function FeedbackFilters({
  filters,
  seasons,
  onChange,
}: Readonly<FeedbackFiltersProps>) {
  const { t } = useI18n()
  const s = t.admin.feedback
  const f = t.feedback

  return (
    <div className='flex flex-wrap items-center gap-2'>
      <FeedbackFilterSelect
        label={s.topic}
        value={filters.topic}
        onChange={(topic) => onChange({ topic })}
        allLabel={s.allTopics}
        options={ALL_TOPICS.map((value) => ({ value, label: f.topics[value] }))}
        dataCy='admin-feedback-filter-topic'
      />
      <FeedbackFilterSelect
        label={s.area}
        value={filters.area}
        onChange={(area) => onChange({ area })}
        allLabel={s.allAreas}
        options={FEEDBACK_AREAS.map((value) => ({ value, label: f.areas[value] }))}
        dataCy='admin-feedback-filter-area'
      />
      <FeedbackFilterSelect
        label={s.season}
        value={filters.season_id}
        onChange={(season_id) => onChange({ season_id })}
        allLabel={s.allSeasons}
        options={seasons.map((season) => ({ value: season.id, label: `S${season.number}` }))}
        dataCy='admin-feedback-filter-season'
      />
      <FeedbackFilterSelect
        label={s.status}
        value={filters.status}
        onChange={(status) => onChange({ status })}
        allLabel={s.allStatuses}
        options={FEEDBACK_STATUSES.map((value) => ({ value, label: f.statuses[value] }))}
        dataCy='admin-feedback-filter-status'
      />
    </div>
  )
}
