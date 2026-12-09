'use client'

import { useState } from 'react'
import { useI18n } from '@/app/i18n'
import ChampionPortrait from '@/components/champion-portrait'
import SupportPortrait from './support-portrait'
import { cn } from '@/app/lib/utils'
import {
  X,
  Minus,
  Plus,
  Swords,
  CircleQuestionMark,
  CheckCircle,
  Ban,
  AlertTriangle,
} from 'lucide-react'
import { MAX_KO_COUNT, formatNodeKo, type WarPlacement } from '@/app/services/war'
import { useWar } from '@/app/contexts/war-context'
import NodeSlot from './node-slot'
import { ConfirmationDialog } from '@/components/confirmation-dialog'
import NodeActionsPopover from './node-actions-popover'
import BoostPopover from './boost-popover'

interface AttackerEntryRowProps {
  placement: WarPlacement
  /** compact: small portraits, hollow frames, no labels — full: large portraits, star frames, player name + node */
  mode?: 'compact' | 'full'
  /** readonly: hides KO controls and remove button */
  readonly?: boolean
}

/**
 * The attacker's name, or the "???" standing for its absence — same slot, same
 * size, so a node nobody is taking reads as a hole rather than as nothing.
 */
function AttackerPseudo({ placement }: Readonly<{ placement: WarPlacement }>) {
  const { t } = useI18n()
  const pseudo = placement.attacker_pseudo
  return (
    <span
      className={cn(
        'text-[10px] truncate',
        pseudo ? 'font-semibold' : 'font-bold tracking-wider text-amber-400/70'
      )}
      title={pseudo ? undefined : t.game.war.noAttackerAssigned}
      data-cy={pseudo ? undefined : `attacker-row-unassigned-${placement.node_number}`}
    >
      {pseudo ?? '???'}
    </span>
  )
}

export default function AttackerEntryRow({
  placement,
  mode = 'compact',
  readonly = false,
}: Readonly<AttackerEntryRowProps>) {
  const { t } = useI18n()
  const {
    handleRemoveAttacker,
    handleAdjustKo,
    handleToggleCombatCompleted,
    handleToggleFightNotDone,
    handleTogglePlanningError,
    canManageWar,
    canPlaceWar,
    isMapReadOnly,
    isMine,
    prefights,
    currentWar,
  } = useWar()
  const maxKo = currentWar?.max_ko_count ?? MAX_KO_COUNT
  const koAtCap = placement.ko_count + placement.assist_ko_count >= maxKo
  // When assisted, only the assistor (or an officer) can toggle combat complete
  const assistorCanManage =
    placement.is_assisted && isMine(placement.assistor_game_account_id ?? '')
  const canToggleComplete = !placement.is_assisted || canManageWar || assistorCanManage
  const [confirmOpen, setConfirmOpen] = useState(false)
  const nodePrefights = prefights.filter((p) => p.target_node_number === placement.node_number)

  const isFull = mode === 'full'
  const portraitSize = isFull ? 55 : 40
  const btnSize = isFull ? 'w-7 h-7' : 'w-5 h-5'
  const iconSize = isFull ? 'w-3.5 h-3.5' : 'w-2.5 h-2.5'
  const swordsSize = isFull ? 'w-6 h-6' : 'w-3 h-3'
  const boxPaddingSize = isFull ? 'px-7 py-2' : 'px-2 py-1.5'

  const showAttackerActions = Boolean(placement.attacker_champion_user_id) && !readonly
  const showControls = !readonly && !isMapReadOnly
  // Compact rows sit in a narrow panel: the controls get their own line on purpose
  // rather than wrapping wherever the portraits run out.
  const controlsOnOwnLine = !isFull && showControls

  return (
    <div
      className={cn(
        'flex flex-wrap items-center gap-x-2 gap-y-1 rounded-md',
        placement.is_combat_completed ? 'bg-green-950/40 border-green-800/40' : 'bg-card',
        boxPaddingSize,
        !isFull && 'border'
      )}
      data-cy={`attacker-entry-node-${placement.node_number}`}
      data-attacker={placement.attacker_champion_name ?? ''}
    >
      <NodeSlot
        nodeNumber={placement.node_number}
        isFull={isFull}
        title={placement.is_attacker_locked ? t.game.war.attackerLocked : undefined}
      />

      <div className='flex items-center gap-1 shrink-0'>
        {showAttackerActions && (
          <NodeActionsPopover
            nodeNumber={placement.node_number}
            gameAccountId={placement.attacker_game_account_id ?? ''}
            championName={placement.attacker_champion_name ?? ''}
            imageUrl={placement.attacker_image_url}
            championClass={placement.attacker_champion_class}
            rarity={placement.attacker_rarity ?? ''}
            size={portraitSize}
            attackPreference={placement.attacker_attack_preference ?? undefined}
            ascension={placement.attacker_ascension ?? 0}
            is_saga_attacker={placement.attacker_is_saga_attacker ?? false}
            is_saga_defender={placement.attacker_is_saga_defender ?? false}
            canManage={!isMapReadOnly}
          />
        )}
        {!showAttackerActions && placement.attacker_image_url && (
          <ChampionPortrait
            imageUrl={placement.attacker_image_url}
            championClass={placement.attacker_champion_class}
            name={placement.attacker_champion_name ?? ''}
            rarity={placement.attacker_rarity ?? ''}
            size={portraitSize}
            attackPreference={placement.attacker_attack_preference ?? undefined}
            ascension={placement.attacker_ascension ?? 0}
            is_saga_attacker={placement.attacker_is_saga_attacker ?? false}
            is_saga_defender={placement.attacker_is_saga_defender ?? false}
            sagaMode='attacker'
          />
        )}
        {!showAttackerActions && !placement.attacker_image_url && (
          <div
            className='rounded shrink-0 bg-muted border border-dashed border-muted-foreground/40 flex items-center justify-center text-muted-foreground/60'
            style={{ width: portraitSize - 8, height: portraitSize - 8 }}
          >
            <CircleQuestionMark className={swordsSize} />
          </div>
        )}
        {placement.attacker_champion_user_id && (
          <BoostPopover
            placement={placement}
            canManage={!readonly && !isMapReadOnly && !placement.is_combat_completed}
          />
        )}
        <Swords className={cn('text-muted-foreground shrink-0', swordsSize)} />
        <ChampionPortrait
          imageUrl={placement.image_url}
          championClass={placement.champion_class}
          name={placement.champion_name}
          rarity={placement.rarity}
          size={portraitSize}
          ascension={placement.ascension}
          is_saga_attacker={placement.is_saga_attacker}
          is_saga_defender={placement.is_saga_defender}
          sagaMode='defender'
        />
        {nodePrefights.map((p) => (
          <div
            key={p.id}
            title={t.game.war.prefight.tooltip}
          >
            <SupportPortrait
              entry={p}
              mode='prefight'
              size={portraitSize}
            />
          </div>
        ))}
      </div>

      {/* Only rendered when it carries something: an always-present spacer would
          cost the row the gap it needs to keep the controls on the first line.
          In full mode it always does — the pseudo, or the "?" standing for its
          absence. Compact mode has no pseudo line at all: the attacker panel
          groups its rows by pseudo, so the "?" is already the group's heading. */}
      {(isFull || placement.is_assisted) && (
        <div className='flex-1 min-w-0 flex items-center gap-1'>
          {isFull && <AttackerPseudo placement={placement} />}
          {placement.is_assisted && (
            <span
              className='text-[9px] font-semibold px-1 py-0.5 rounded bg-amber-500/20 text-amber-400 shrink-0'
              data-cy={`assisted-badge-node-${placement.node_number}`}
            >
              {t.game.war.assist.badge}
            </span>
          )}
          {placement.is_assisted && showControls && (
            <span
              className='text-[9px] font-mono text-muted-foreground shrink-0'
              data-cy={`ko-total-node-${placement.node_number}`}
            >
              {formatNodeKo(placement)} {t.game.war.progressKo}
            </span>
          )}
        </div>
      )}

      {placement.attacker_champion_user_id && (
        <div
          className={cn(
            'flex items-center gap-2',
            controlsOnOwnLine
              ? 'basis-full justify-between border-t border-border/50 pt-1.5'
              : 'ml-auto shrink-0'
          )}
        >
          {!showControls && (
            <span
              className={cn('font-mono text-muted-foreground', isFull ? 'text-sm' : 'text-xs')}
              data-cy={`ko-total-node-${placement.node_number}`}
            >
              {formatNodeKo(placement)} {t.game.war.progressKo}
            </span>
          )}
          {showControls && (
            <>
              <div className='flex items-center gap-2'>
                {canToggleComplete && (
                  <button
                    type='button'
                    className={cn(
                      'rounded-full flex items-center justify-center shrink-0 transition-colors',
                      placement.is_combat_completed
                        ? 'bg-red-700/80 hover:bg-red-700 text-white'
                        : 'bg-green-700 text-muted-foreground hover:text-white',
                      btnSize
                    )}
                    onClick={() => handleToggleCombatCompleted(placement.node_number)}
                    title={
                      placement.is_combat_completed
                        ? t.game.war.markCombatUndone
                        : t.game.war.markCombatDone
                    }
                    data-cy={`combat-complete-node-${placement.node_number}`}
                  >
                    {placement.is_combat_completed ? (
                      <X className={cn(iconSize)} />
                    ) : (
                      <CheckCircle className={cn(iconSize)} />
                    )}
                  </button>
                )}

                {!placement.is_combat_completed && (
                  <div
                    className='flex items-center gap-1'
                    data-cy={`ko-counter-node-${placement.node_number}`}
                  >
                    <button
                      type='button'
                      className={cn(
                        'rounded flex items-center justify-center text-xs',
                        'bg-muted hover:bg-accent transition-colors',
                        btnSize,
                        placement.ko_count <= 0 && 'opacity-40 cursor-not-allowed'
                      )}
                      onClick={() =>
                        placement.ko_count > 0 && handleAdjustKo(placement.node_number, -1)
                      }
                      disabled={placement.ko_count <= 0}
                      data-cy={`ko-dec-node-${placement.node_number}`}
                    >
                      <Minus className={cn(iconSize)} />
                    </button>
                    <span
                      className={cn(
                        'font-mono text-center',
                        isFull ? 'text-sm w-5' : 'text-xs w-4'
                      )}
                      data-cy={`ko-value-node-${placement.node_number}`}
                    >
                      {placement.ko_count}
                    </span>
                    <button
                      type='button'
                      className={cn(
                        'rounded flex items-center justify-center text-xs bg-muted hover:bg-accent transition-colors',
                        btnSize,
                        koAtCap && 'opacity-40 cursor-not-allowed'
                      )}
                      onClick={() =>
                        !koAtCap && handleAdjustKo(placement.node_number, 1)
                      }
                      disabled={koAtCap}
                      data-cy={`ko-inc-node-${placement.node_number}`}
                    >
                      <Plus className={cn(iconSize)} />
                    </button>
                  </div>
                )}

                {placement.is_combat_completed && (
                  <span
                    className={cn(
                      'font-mono text-center text-green-400',
                      isFull ? 'text-sm w-5' : 'text-xs w-4'
                    )}
                    data-cy={`ko-value-node-${placement.node_number}`}
                  >
                    {placement.ko_count}
                  </span>
                )}
              </div>
              <div className='flex items-center gap-1.5'>
                {canPlaceWar && !placement.is_combat_completed && (
                  <button
                    type='button'
                    className={cn(
                      'rounded-full flex items-center justify-center shrink-0 transition-colors',
                      placement.is_fight_not_done
                        ? 'bg-amber-500 text-white hover:bg-amber-600'
                        : 'bg-muted text-muted-foreground hover:text-amber-400',
                      btnSize,
                      placement.is_planning_error && 'opacity-40 cursor-not-allowed'
                    )}
                    onClick={() =>
                      !placement.is_planning_error &&
                      handleToggleFightNotDone(placement.node_number)
                    }
                    title={
                      placement.is_fight_not_done
                        ? t.game.war.unmarkFightNotDone
                        : t.game.war.markFightNotDone
                    }
                    data-cy={`fight-not-done-node-${placement.node_number}`}
                  >
                    <Ban className={cn(iconSize)} />
                  </button>
                )}

                {canPlaceWar && (
                  <button
                    type='button'
                    className={cn(
                      'rounded-full flex items-center justify-center flex-shrink-0 transition-colors',
                      placement.is_planning_error
                        ? 'bg-amber-500 text-white hover:bg-amber-600'
                        : 'bg-muted text-muted-foreground hover:text-amber-400',
                      btnSize,
                      placement.is_fight_not_done && 'opacity-40 cursor-not-allowed'
                    )}
                    onClick={() =>
                      !placement.is_fight_not_done &&
                      handleTogglePlanningError(placement.node_number)
                    }
                    title={
                      placement.is_planning_error
                        ? t.game.war.unmarkPlanningError
                        : t.game.war.markPlanningError
                    }
                    data-cy={`planning-error-node-${placement.node_number}`}
                  >
                    <AlertTriangle className={cn(iconSize)} />
                  </button>
                )}

                {!placement.is_combat_completed && !placement.is_attacker_locked && (
                  <>
                    <span
                      aria-hidden
                      className='mx-0.5 h-4 w-px bg-border'
                    />
                    <button
                      type='button'
                      className={cn(
                        'rounded-full bg-red-600/80 hover:bg-red-600 text-white flex items-center justify-center shrink-0',
                        btnSize
                      )}
                      onClick={() => setConfirmOpen(true)}
                      title={t.game.war.removeAttacker}
                      data-cy={`remove-attacker-node-${placement.node_number}`}
                    >
                      <X className={cn(iconSize)} />
                    </button>
                    <ConfirmationDialog
                      open={confirmOpen}
                      onOpenChange={setConfirmOpen}
                      title={t.game.war.removeAttackerConfirmTitle}
                      description={t.game.war.removeAttackerConfirmDesc}
                      onConfirm={() => handleRemoveAttacker(placement.node_number)}
                      variant='destructive'
                    />
                  </>
                )}
              </div>
            </>
          )}
        </div>
      )}
    </div>
  )
}
