'use client'

import { ChevronDown, Swords } from 'lucide-react'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { slotKey, type WarPlacement } from '@/app/services/war'
import { useWar } from '@/app/contexts/war-context'
import AttackerEntryRow from './attacker-entry-row'
import PrefightEntryRow from './prefight-entry-row'
import AssistAssignmentRow from './assist-assignment-row'
import AttackerMemberPortraits from './attacker-member-portraits'
import { WarMode } from './war-types'
import type { fightStateFilter } from './war-tab'

interface AttackerMemberGroupProps {
  pseudo: string
  entries: WarPlacement[]
  assists: WarPlacement[]
  maxAttackers: number
  combatFilter: fightStateFilter
  exporting: boolean
  open: boolean
  onOpenChange: (open: boolean) => void
  onMasteryClick: (gameAccountId: string) => void
}

export default function AttackerMemberGroup({
  pseudo,
  entries,
  assists,
  maxAttackers,
  combatFilter,
  exporting,
  open,
  onOpenChange,
  onMasteryClick,
}: Readonly<AttackerMemberGroupProps>) {
  const { t } = useI18n()
  const { placements, warMode, synergies, prefights } = useWar()
  const readonly = warMode !== WarMode.Attackers

  const nodeAttackerIds = new Set(
    entries.map((e) => e.attacker_champion_user_id).filter(Boolean) as string[]
  )
  const memberSynergies = synergies.filter((s) => s.game_pseudo === pseudo)
  const memberPrefights = prefights.filter((p) => p.game_pseudo === pseudo)
  const synergyOnly = memberSynergies.filter((s) => !nodeAttackerIds.has(slotKey(s)))
  const prefightOnly = [
    ...new Map(
      memberPrefights.filter((p) => !nodeAttackerIds.has(slotKey(p))).map((p) => [slotKey(p), p])
    ).values(),
  ]
  const totalSlots = new Set([
    ...nodeAttackerIds,
    ...memberSynergies.map((s) => slotKey(s)),
    ...memberPrefights.map((p) => slotKey(p)),
    ...assists.map((a) => a.assistor_champion_user_id).filter(Boolean),
  ]).size
  const nodePortraits = entries.filter(
    (p, i, arr) =>
      arr.findIndex((q) => q.attacker_champion_user_id === p.attacker_champion_user_id) === i
  )

  const done = entries.filter((e) => e.is_combat_completed).length
  const kos = entries.reduce((sum, e) => sum + e.ko_count, 0)
  const finished = entries.length > 0 && done === entries.length && kos === 0
  const gameAccountId = entries[0]?.attacker_game_account_id

  return (
    <Collapsible
      open={open}
      onOpenChange={onOpenChange}
      className={cn(finished && !open && 'opacity-60')}
    >
      <div
        className='flex items-center gap-1.5 mb-1.5 px-1'
        data-cy={`attacker-member-${pseudo}`}
      >
        <CollapsibleTrigger
          className='flex items-center gap-1.5 text-left'
          data-cy={`attacker-member-toggle-${pseudo}`}
        >
          {!exporting && (
            <ChevronDown
              className={cn(
                'size-3.5 shrink-0 text-muted-foreground transition-transform',
                !open && '-rotate-90'
              )}
            />
          )}
          <span className='text-xs font-semibold text-muted-foreground uppercase tracking-wide'>
            {pseudo}
          </span>
          <span className='text-primary font-bold text-xs'>
            {t.game.war.memberAttackers
              .replace('{count}', String(totalSlots))
              .replace('{max}', String(maxAttackers))}
          </span>
          {entries.length > 0 && (
            <span
              className='text-xs text-muted-foreground'
              data-cy={`attacker-member-fights-${pseudo}`}
            >
              {t.game.war.memberFights
                .replace('{done}', String(done))
                .replace('{total}', String(entries.length))}
            </span>
          )}
          {entries.length > 0 && (
            <span
              className={cn(
                'text-xs font-semibold',
                kos > 0 ? 'text-destructive' : 'text-muted-foreground'
              )}
              data-cy={`attacker-member-kos-${pseudo}`}
            >
              {t.game.war.memberKos.replace('{count}', String(kos))}
            </span>
          )}
        </CollapsibleTrigger>
        {!exporting && gameAccountId && (
          <button
            type='button'
            onClick={() => onMasteryClick(gameAccountId)}
            className='text-muted-foreground hover:text-foreground transition-colors ml-auto'
            title={t.mastery.title}
          >
            <Swords size={13} />
          </button>
        )}
        <AttackerMemberPortraits
          nodePortraits={nodePortraits}
          synergyOnly={synergyOnly}
          prefightOnly={prefightOnly}
        />
      </div>

      <CollapsibleContent className='flex flex-col gap-1.5'>
        {[...entries]
          .sort((a, b) => a.node_number - b.node_number)
          .map((placement) => (
            <div
              key={placement.id}
              className={cn(
                combatFilter === 'todo' && placement.is_combat_completed && 'opacity-60',
                combatFilter === 'done' && !placement.is_combat_completed && 'opacity-60'
              )}
            >
              <AttackerEntryRow
                placement={placement}
                readonly={readonly}
              />
            </div>
          ))}
        {memberPrefights.map((pf) => (
          <PrefightEntryRow
            key={pf.id}
            prefight={pf}
            targetPlacement={placements.find((p) => p.node_number === pf.target_node_number)}
            readonly={readonly}
          />
        ))}
        {assists.map((p) => (
          <AssistAssignmentRow
            key={`assist-${p.node_number}`}
            placement={p}
            readonly={readonly}
          />
        ))}
      </CollapsibleContent>
    </Collapsible>
  )
}
