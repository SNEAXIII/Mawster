'use client'

import { type ReactNode, useState } from 'react'
import { AlertTriangle, Ban } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { useWar } from '@/app/contexts/war-context'
import type { WarPlacement } from '@/app/services/war'
import { NOT_FOUGHT_KOS } from '@/app/services/statistics'
import { ConfirmationDialog } from '@/components/confirmation-dialog'

type Flag = 'notDone' | 'planningError'

type FightFlagControlsProps = Readonly<{
  placement: WarPlacement
  btnSize: string
  iconSize: string
  /** The fight as the dialog shows it — the caller's own row, read-only. */
  preview: ReactNode
}>

function flagButtonClass(active: boolean, blocked: boolean, btnSize: string) {
  return cn(
    'rounded-full flex items-center justify-center shrink-0 transition-colors',
    active
      ? 'bg-amber-500 text-white hover:bg-amber-600'
      : 'bg-muted text-muted-foreground hover:text-amber-400',
    btnSize,
    blocked && 'opacity-40 cursor-not-allowed'
  )
}

/**
 * Not-fought and planning-error toggles. Setting either rewrites the players' ratio,
 * so it goes through a dialog spelling out what changes; clearing it does not.
 */
export default function FightFlagControls({
  placement,
  btnSize,
  iconSize,
  preview,
}: FightFlagControlsProps) {
  const { t } = useI18n()
  const w = t.game.war
  const { handleToggleFightNotDone, handleTogglePlanningError, canPlaceWar } = useWar()
  const [pending, setPending] = useState<Flag | null>(null)
  const node = placement.node_number

  const toggle = (flag: Flag) =>
    flag === 'notDone' ? handleToggleFightNotDone(node) : handleTogglePlanningError(node)

  const request = (flag: Flag, active: boolean) => (active ? toggle(flag) : setPending(flag))

  const pseudo = placement.attacker_pseudo
  const assistor = placement.is_assisted ? placement.assistor_pseudo : null
  const effects =
    pending === 'notDone'
      ? [
          pseudo
            ? w.fightNotDoneEffectKos
                .replace('{pseudo}', pseudo)
                .replace('{kos}', String(NOT_FOUGHT_KOS))
            : w.fightFlagEffectNoAttacker,
          w.fightNotDoneEffectKoIgnored,
          w.fightFlagEffectUndo,
        ]
      : [
          pseudo
            ? w.planningErrorEffectRatio.replace('{pseudo}', pseudo)
            : w.fightFlagEffectNoAttacker,
          ...(assistor ? [w.planningErrorEffectAssist.replace('{pseudo}', assistor)] : []),
          w.planningErrorEffectDeaths,
          w.fightFlagEffectUndo,
        ]

  return (
    <>
      {canPlaceWar && placement.fight_status !== 'completed' && (
        <button
          type='button'
          className={flagButtonClass(
            placement.fight_status === 'not_done',
            placement.is_planning_error,
            btnSize
          )}
          onClick={() =>
            !placement.is_planning_error &&
            request('notDone', placement.fight_status === 'not_done')
          }
          title={placement.fight_status === 'not_done' ? w.unmarkFightNotDone : w.markFightNotDone}
          data-cy={`fight-not-done-node-${node}`}
        >
          <Ban className={iconSize} />
        </button>
      )}

      {canPlaceWar && (
        <button
          type='button'
          className={flagButtonClass(
            placement.is_planning_error,
            placement.fight_status === 'not_done',
            btnSize
          )}
          onClick={() =>
            placement.fight_status !== 'not_done' &&
            request('planningError', placement.is_planning_error)
          }
          title={placement.is_planning_error ? w.unmarkPlanningError : w.markPlanningError}
          data-cy={`planning-error-node-${node}`}
        >
          <AlertTriangle className={iconSize} />
        </button>
      )}

      <ConfirmationDialog
        open={pending !== null}
        onOpenChange={(open) => !open && setPending(null)}
        onConfirm={() => pending && toggle(pending)}
        title={(pending === 'notDone'
          ? w.fightNotDoneConfirmTitle
          : w.planningErrorConfirmTitle
        ).replace('{node}', String(node))}
        description={w.fightFlagConfirmDesc}
        confirmText={pending === 'notDone' ? w.markFightNotDone : w.markPlanningError}
        dataCy={`fight-flag-dialog-${node}`}
      >
        <div className='flex justify-center py-2'>{preview}</div>
        <ul className='list-disc space-y-1 pl-5 text-sm text-muted-foreground'>
          {effects.map((effect) => (
            <li key={effect}>{effect}</li>
          ))}
        </ul>
      </ConfirmationDialog>
    </>
  )
}
