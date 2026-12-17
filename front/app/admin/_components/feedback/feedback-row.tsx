'use client'

import { useState } from 'react'
import { useI18n } from '@/app/i18n'
import { cn, formatDate } from '@/app/lib/utils'
import { TableCell, TableRow } from '@/components/ui/table'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { FEEDBACK_STATUSES, type AdminFeedback, type FeedbackStatus } from '@/app/services/feedback'
import FeedbackRatingsSummary from '@/components/feedback/feedback-ratings-summary'

interface FeedbackRowProps {
  item: AdminFeedback
  onOpen: (item: AdminFeedback) => void
  onStatusChange: (item: AdminFeedback, status: FeedbackStatus) => void
}

export default function FeedbackRow({ item, onOpen, onStatusChange }: Readonly<FeedbackRowProps>) {
  const { t, locale } = useI18n()
  const [expanded, setExpanded] = useState(false)
  const f = t.feedback

  const toggle = () => {
    if (!expanded) onOpen(item)
    setExpanded(!expanded)
  }

  return (
    <TableRow
      data-cy={`admin-feedback-row-${item.id}`}
      className={cn(item.status === 'sent' && 'font-medium')}
    >
      <TableCell className='whitespace-nowrap text-xs'>
        {formatDate(item.created_at, locale, 'medium')}
      </TableCell>
      <TableCell className='text-xs'>{item.author_login}</TableCell>
      <TableCell className='text-xs'>
        {f.topics[item.topic]}
        {item.area && <span className='text-muted-foreground'> · {f.areas[item.area]}</span>}
        {item.season_number !== null && (
          <span className='text-muted-foreground'> · S{item.season_number}</span>
        )}
      </TableCell>
      <TableCell>
        <FeedbackRatingsSummary ratings={item} />
      </TableCell>
      <TableCell className='max-w-md text-xs'>
        {item.body && (
          <button
            type='button'
            onClick={toggle}
            data-cy='admin-feedback-body'
            className={cn('text-left whitespace-pre-line', !expanded && 'line-clamp-2')}
          >
            {item.body}
          </button>
        )}
        {item.vision_import_id && (
          <p className='mt-1 text-muted-foreground'>
            {t.admin.feedback.visionImport.replace('{id}', item.vision_import_id.slice(0, 8))}
          </p>
        )}
      </TableCell>
      <TableCell>
        <Select
          value={item.status}
          onValueChange={(status) => status && onStatusChange(item, status as FeedbackStatus)}
        >
          <SelectTrigger
            className='h-8 w-28 text-xs'
            data-cy='admin-feedback-status'
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {FEEDBACK_STATUSES.map((status) => (
              <SelectItem
                key={status}
                value={status}
                data-cy={`admin-feedback-status-${status}`}
              >
                {f.statuses[status]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </TableCell>
    </TableRow>
  )
}
