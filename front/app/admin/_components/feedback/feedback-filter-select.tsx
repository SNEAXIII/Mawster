'use client'

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

const ALL = 'all'

interface FeedbackFilterSelectProps {
  label: string
  value: string
  onChange: (value: string) => void
  allLabel: string
  options: { value: string; label: string }[]
  dataCy: string
}

export default function FeedbackFilterSelect({
  label,
  value,
  onChange,
  allLabel,
  options,
  dataCy,
}: Readonly<FeedbackFilterSelectProps>) {
  return (
    <Select
      value={value || ALL}
      onValueChange={(next) => onChange(next === ALL ? '' : next)}
    >
      <SelectTrigger
        className='h-8 w-full text-xs sm:w-44'
        aria-label={label}
        data-cy={dataCy}
      >
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem
          value={ALL}
          data-cy={`${dataCy}-all`}
        >
          {allLabel}
        </SelectItem>
        {options.map((option) => (
          <SelectItem
            key={option.value}
            value={option.value}
            data-cy={`${dataCy}-${option.value}`}
          >
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
