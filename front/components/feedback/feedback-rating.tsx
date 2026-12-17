'use client'

import { Star } from 'lucide-react'
import { cn } from '@/app/lib/utils'

interface FeedbackRatingProps {
  value: number | null
  onChange: (value: number | null) => void
  label: string
  dataCy: string
}

/** One to five stars; clicking the current value clears it. */
export default function FeedbackRating({
  value,
  onChange,
  label,
  dataCy,
}: Readonly<FeedbackRatingProps>) {
  return (
    <div
      role='radiogroup'
      aria-label={label}
      className='flex gap-1'
    >
      {[1, 2, 3, 4, 5].map((star) => (
        <button
          key={star}
          type='button'
          role='radio'
          aria-checked={value === star}
          aria-label={String(star)}
          data-cy={`${dataCy}-${star}`}
          onClick={() => onChange(value === star ? null : star)}
          className='rounded-sm p-0.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
        >
          <Star
            className={cn(
              'size-5 text-muted-foreground',
              value !== null && star <= value && 'fill-amber-400 text-amber-400'
            )}
          />
        </button>
      ))}
    </div>
  )
}
