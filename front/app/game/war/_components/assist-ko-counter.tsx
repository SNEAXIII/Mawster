'use client'

import { FiMinus, FiPlus } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { MAX_KO_COUNT, type WarPlacement } from '@/app/services/war'
import { useWar } from '@/app/contexts/war-context'

interface AssistKoCounterProps {
  placement: WarPlacement
  isFull: boolean
  /** readonly: the value alone, no buttons */
  readonly: boolean
}

/** The Assistor's own KOs on the node, sharing the node's KO cap with the Attacker. */
export default function AssistKoCounter({
  placement,
  isFull,
  readonly,
}: Readonly<AssistKoCounterProps>) {
  const { t } = useI18n()
  const { handleAdjustAssistKo, currentWar } = useWar()
  const n = placement.node_number
  const value = placement.assist_ko_count
  const atCap = placement.ko_count + value >= (currentWar?.max_ko_count ?? MAX_KO_COUNT)
  const btnSize = isFull ? 'w-7 h-7' : 'w-5 h-5'
  const iconSize = isFull ? 'w-3.5 h-3.5' : 'w-2.5 h-2.5'
  const btnClass =
    'rounded flex items-center justify-center bg-muted hover:bg-accent transition-colors'

  const valueSpan = (
    <span
      className={cn('font-mono text-center', isFull ? 'text-sm w-5' : 'text-xs w-4')}
      data-cy={`assist-ko-value-node-${n}`}
    >
      {value}
    </span>
  )

  if (readonly || placement.fight_status === 'completed') {
    return (
      <span
        className='flex items-center text-muted-foreground shrink-0'
        title={t.game.war.assist.ko}
      >
        {valueSpan}
        <span className={isFull ? 'text-sm' : 'text-xs'}>{t.game.war.progressKo}</span>
      </span>
    )
  }

  return (
    <div
      className='flex items-center gap-1 shrink-0'
      title={t.game.war.assist.ko}
      data-cy={`assist-ko-counter-node-${n}`}
    >
      <button
        type='button'
        className={cn(btnClass, btnSize, value <= 0 && 'opacity-40 cursor-not-allowed')}
        onClick={() => value > 0 && handleAdjustAssistKo(n, -1)}
        disabled={value <= 0}
        aria-label={t.game.war.assist.koDecrease}
        title={t.game.war.assist.koDecrease}
        data-cy={`assist-ko-dec-node-${n}`}
      >
        <FiMinus className={iconSize} />
      </button>
      {valueSpan}
      <button
        type='button'
        className={cn(btnClass, btnSize, atCap && 'opacity-40 cursor-not-allowed')}
        onClick={() => !atCap && handleAdjustAssistKo(n, 1)}
        disabled={atCap}
        aria-label={t.game.war.assist.koIncrease}
        title={t.game.war.assist.koIncrease}
        data-cy={`assist-ko-inc-node-${n}`}
      >
        <FiPlus className={iconSize} />
      </button>
    </div>
  )
}
