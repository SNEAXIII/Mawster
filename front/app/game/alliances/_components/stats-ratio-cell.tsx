'use client'

import { useI18n } from '@/app/i18n'
import { NOT_FOUGHT_KOS, type PlayerSeasonStats } from '@/app/services/statistics'
import { TableCell } from '@/components/ui/table'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'

type StatsRatioCellProps = Readonly<{
  row: PlayerSeasonStats
  className: string
}>

/** The ratio without the not-fought penalty — the backend formula minus that term. */
function ratioWithoutNotFought(row: PlayerSeasonStats) {
  if (row.total_fights === 0) return 100
  return (1 - row.total_kos / row.total_fights) * 100
}

/**
 * A ratio pulled down by not-fought fights is underlined and explains the penalty on
 * hover; every other ratio reads as a plain number.
 */
export function StatsRatioCell({ row, className }: StatsRatioCellProps) {
  const { t } = useI18n()
  const value = `${row.ratio.toFixed(1)}%`

  if (row.total_not_fought === 0) {
    return <TableCell className={`py-1.5 text-right ${className}`}>{value}</TableCell>
  }

  const hint = t.game.alliances.statistics.ratioNotFoughtHint
    .replace('{count}', String(row.total_not_fought))
    .replaceAll('{kos}', String(NOT_FOUGHT_KOS))
    .replace('{ratio}', ratioWithoutNotFought(row).toFixed(1))

  return (
    <TableCell className={`py-1.5 text-right ${className}`}>
      <TooltipProvider>
        <Tooltip>
          <TooltipTrigger asChild>
            <span
              className='cursor-help underline decoration-dotted underline-offset-4'
              data-cy={`ratio-not-fought-${row.id}`}
            >
              {value}
            </span>
          </TooltipTrigger>
          <TooltipContent className='max-w-xs whitespace-pre-line text-left'>{hint}</TooltipContent>
        </Tooltip>
      </TooltipProvider>
    </TableCell>
  )
}
