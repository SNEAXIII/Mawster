'use client'

import type { ReactNode } from 'react'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { ErrorBanner } from '@/components/error-banner'
import {
  FEEDBACK_AREAS,
  FEEDBACK_BODY_MAX_LENGTH,
  FEEDBACK_TOPICS,
  type FeedbackArea,
  type FeedbackTopic,
} from '@/app/services/feedback'
import FeedbackRating from './feedback-rating'
import FeedbackAscensionHint from './feedback-ascension-hint'
import { useFeedbackForm, type FeedbackPrefill } from './use-feedback-form'

interface FeedbackFormProps {
  prefill: FeedbackPrefill
  /** A Feedback Prompt fixes the topic: the dropdown is hidden. */
  lockedTopic?: boolean
  onSent: () => void
  /** Extra buttons beside "Send", e.g. a Feedback Prompt's decline. */
  actions?: ReactNode
  /** Called when a link inside the form leaves the dialog. */
  onLeave?: () => void
}

export default function FeedbackForm({
  prefill,
  lockedTopic = false,
  onSent,
  actions,
  onLeave,
}: Readonly<FeedbackFormProps>) {
  const { t } = useI18n()
  const form = useFeedbackForm(prefill, onSent)
  const f = t.feedback

  return (
    <div className='flex flex-col gap-4'>
      {!lockedTopic && (
        <div className='flex flex-col gap-2'>
          <Label>{f.topicLabel}</Label>
          <Select
            value={form.topic ?? ''}
            onValueChange={(v) => v && form.changeTopic(v as FeedbackTopic)}
          >
            <SelectTrigger data-cy='feedback-topic'>
              <SelectValue placeholder={f.topicPlaceholder} />
            </SelectTrigger>
            <SelectContent>
              {FEEDBACK_TOPICS.map((topic) => (
                <SelectItem
                  key={topic}
                  value={topic}
                  data-cy={`feedback-topic-${topic}`}
                >
                  {f.topics[topic]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}
      {form.needsArea && (
        <div className='flex flex-col gap-2'>
          <Label>{f.areaLabel}</Label>
          <Select
            value={form.area ?? ''}
            onValueChange={(v) => v && form.setArea(v as FeedbackArea)}
          >
            <SelectTrigger data-cy='feedback-area'>
              <SelectValue placeholder={f.areaPlaceholder} />
            </SelectTrigger>
            <SelectContent>
              {FEEDBACK_AREAS.map((area) => (
                <SelectItem
                  key={area}
                  value={area}
                  data-cy={`feedback-area-${area}`}
                >
                  {f.areas[area]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}
      {form.needsArea && form.area === 'roster' && <FeedbackAscensionHint onLeave={onLeave} />}
      <div className='flex flex-col gap-2'>
        <Label htmlFor='feedback-body'>{f.bodyLabel}</Label>
        <textarea
          id='feedback-body'
          value={form.body}
          onChange={(e) => form.setBody(e.target.value)}
          placeholder={f.bodyPlaceholder}
          maxLength={FEEDBACK_BODY_MAX_LENGTH}
          data-cy='feedback-body'
          className='min-h-28 w-full rounded-md border border-input bg-background p-2 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
        />
        <span className='self-end text-xs text-muted-foreground'>
          {form.body.length} / {FEEDBACK_BODY_MAX_LENGTH}
        </span>
      </div>
      <div className='flex flex-col gap-2'>
        <Label>{f.ratingLabel}</Label>
        <FeedbackRating
          value={form.rating}
          onChange={form.setRating}
          label={f.ratingLabel}
        />
      </div>
      <ErrorBanner
        message={form.error}
        reportable={false}
      />
      <div className='flex flex-wrap justify-end gap-2'>
        {actions}
        <Button
          onClick={() => void form.submit()}
          disabled={!form.canSubmit}
          data-cy='feedback-submit'
        >
          {f.submit}
        </Button>
      </div>
    </div>
  )
}
