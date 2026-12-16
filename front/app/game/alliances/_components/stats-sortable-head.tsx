'use client'

import { ChevronUp, ChevronDown, ChevronsUpDown } from 'lucide-react'
import { TableHead } from '@/components/ui/table'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'
import type { SortDir, SortField } from './alliance-stats-table'

type SortableHeadProps = Readonly<{
  label: string
  /** How the column is computed: underlines the label and shows on hover. */
  hint?: string
  field: SortField
  sortField: SortField
  sortDir: SortDir
  onSort: (f: SortField) => void
}>

export function SortableHead({
  label,
  hint,
  field,
  sortField,
  sortDir,
  onSort,
}: SortableHeadProps) {
  const active = sortField === field
  const DirectionIcon = sortDir === 'asc' ? ChevronUp : ChevronDown
  const Icon = active ? DirectionIcon : ChevronsUpDown
  const button = (
    <button
      type='button'
      onClick={() => onSort(field)}
      className='inline-flex items-center justify-end gap-1 w-full hover:text-foreground transition-colors'
      data-cy={hint ? `stats-hint-${field}` : undefined}
    >
      <span className={hint ? 'underline decoration-dotted underline-offset-4' : undefined}>
        {label}
      </span>
      <Icon className={`h-3.5 w-3.5 shrink-0 ${active ? 'text-foreground' : 'opacity-40'}`} />
    </button>
  )

  return (
    <TableHead className='text-right'>
      {hint ? (
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger asChild>{button}</TooltipTrigger>
            <TooltipContent className='max-w-xs whitespace-pre-line text-left font-normal'>
              {hint}
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
      ) : (
        button
      )}
    </TableHead>
  )
}
