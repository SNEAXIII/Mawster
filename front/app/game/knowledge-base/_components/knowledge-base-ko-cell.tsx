'use client'
import { useI18n } from '@/app/i18n'
import type { FightRecord } from '@/app/services/fight-records'
import { cn } from '@/app/lib/utils'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'
import { COMPACT_COL } from './knowledge-base-columns'

/** KO cell: `Attacker+Assistor` when the node had an Assistor, the Attacker's alone otherwise. */
export default function KoCell({ record: r }: Readonly<{ record: FightRecord }>) {
  const { t } = useI18n()
  const kb = t.game.knowledgeBase
  const assisted = r.assisted || r.assist_ko_count > 0
  const total = r.ko_count + r.assist_ko_count
  const value = (
    <span data-cy={`fight-record-ko-${r.id}`}>
      {assisted ? `${r.ko_count}+${r.assist_ko_count}` : r.ko_count}
    </span>
  )

  return (
    <td
      className={cn(COMPACT_COL, 'py-2', total ? 'text-red-500' : 'text-green-500')}
      data-cy='fight-record-ko'
    >
      {assisted ? (
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger asChild>{value}</TooltipTrigger>
            <TooltipContent>
              <div>{kb.koAttacker.replace('{count}', String(r.ko_count))}</div>
              <div>{kb.koAssist.replace('{count}', String(r.assist_ko_count))}</div>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
      ) : (
        value
      )}
    </td>
  )
}
