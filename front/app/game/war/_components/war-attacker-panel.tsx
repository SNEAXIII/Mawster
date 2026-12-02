'use client'

import { useState, type RefObject } from 'react'
import { useI18n } from '@/app/i18n'
import PlayerFilterSelect from '@/app/game/_components/player-filter-select'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import type { WarPlacement } from '@/app/services/war'
import type { SeasonFormat } from '@/app/services/season'
import { useWar } from '@/app/contexts/war-context'
import { useGameAccounts } from '@/app/contexts/game-accounts-context'
import AttackerMemberGroup from './attacker-member-group'
import MasteryDialog from '@/app/game/account/_components/mastery-dialog'
import { cn } from '@/app/lib/utils'
import { ChevronsDownUp, ChevronsUpDown } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { fightStateFilter } from './war-tab'
import ExportHeader from '@/app/game/_components/export-header'

interface MemberGroup {
  pseudo: string
  entries: WarPlacement[]
}

interface WarAttackerPanelProps {
  playerFilter: string
  onPlayerChange: (v: string) => void
  combatFilter: fightStateFilter
  onCombatFilterChange: (v: fightStateFilter) => void
  exporting?: boolean
  exportRef?: RefObject<HTMLDivElement | null>
  nodeCount?: number
  maxAttackers?: number
  format?: SeasonFormat
  /** Off where only one player's fights show, like the Player Dashboard. */
  foldable?: boolean
}

// Members with no node (prefight/assist only) sort after those who fight one.
function firstNode(group: MemberGroup): number {
  return Math.min(Infinity, ...group.entries.map((e) => e.node_number))
}

function compareGroups(a: MemberGroup, b: MemberGroup, format: SeasonFormat, exporting: boolean) {
  if (format === 'big_thing') {
    const nodeDiff = firstNode(a) - firstNode(b)
    if (nodeDiff !== 0 && !Number.isNaN(nodeDiff)) return nodeDiff
  } else if (exporting) {
    return b.entries.length - a.entries.length
  }
  return a.pseudo.localeCompare(b.pseudo)
}

export default function WarAttackerPanel({
  playerFilter,
  onPlayerChange,
  combatFilter,
  onCombatFilterChange,
  exporting = false,
  exportRef,
  nodeCount = 50,
  maxAttackers = 3,
  format = 'regular',
  foldable = true,
}: Readonly<WarAttackerPanelProps>) {
  const { t } = useI18n()
  const {
    placements,
    prefights,
    isWarClosed,
    selectedBg,
    alliances,
    selectedAllianceId,
    currentWar,
  } = useWar()
  const selectedAlliance = alliances.find((a) => a.id === selectedAllianceId) ?? null
  const [masteryTarget, setMasteryTarget] = useState<{
    gameAccountId: string
    pseudo: string
  } | null>(null)
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  const [expandAll, setExpandAll] = useState(false)
  const toggleExpandAll = () => {
    setExpandAll((prev) => !prev)
    setToggled({})
  }
  const { accounts } = useGameAccounts()
  const myPseudos = new Set(accounts.map((a) => a.game_pseudo))

  const assigned = placements.filter((p) => p.attacker_champion_user_id !== null)

  // Group by attacker member (node attackers)
  const groupMap = new Map<string, MemberGroup>()
  for (const p of assigned) {
    const pseudo = p.attacker_pseudo ?? '?'
    if (!groupMap.has(pseudo)) {
      groupMap.set(pseudo, { pseudo, entries: [] })
    }
    groupMap.get(pseudo)!.entries.push(p)
  }
  // Also include prefight-only providers (no node assignments)
  for (const pf of prefights) {
    if (!groupMap.has(pf.game_pseudo)) {
      groupMap.set(pf.game_pseudo, { pseudo: pf.game_pseudo, entries: [] })
    }
  }
  // Build assist assignments grouped by assistor pseudo
  const assistsByPseudo = new Map<string, WarPlacement[]>()
  for (const p of placements) {
    if (p.is_assisted && p.assistor_pseudo) {
      if (!assistsByPseudo.has(p.assistor_pseudo)) assistsByPseudo.set(p.assistor_pseudo, [])
      assistsByPseudo.get(p.assistor_pseudo)!.push(p)
    }
  }
  // Include assistor-only members in the group map
  for (const [pseudo] of assistsByPseudo) {
    if (!groupMap.has(pseudo)) groupMap.set(pseudo, { pseudo, entries: [] })
  }

  const players = [
    ...new Set([
      ...(placements.map((p) => p.attacker_pseudo).filter(Boolean) as string[]),
      ...(placements.filter((p) => p.assistor_pseudo).map((p) => p.assistor_pseudo) as string[]),
    ]),
  ].sort((a, b) => a.localeCompare(b))

  const groups = Array.from(groupMap.values()).sort((a, b) =>
    compareGroups(a, b, format, exporting)
  )

  return (
    <div
      ref={exportRef}
      className={cn('flex flex-col gap-3', exporting ? 'p-2 bg-black' : 'min-h-0 flex-1')}
      data-cy='war-attacker-panel'
    >
      {exporting && selectedAlliance && (
        <ExportHeader
          allianceTag={selectedAlliance.tag}
          allianceName={selectedAlliance.name}
          modeLabel={t.game.war.modeAttackers}
          bg={selectedBg}
          opponentName={currentWar?.opponent_name}
        />
      )}
      {!exporting && (
        <div className='flex items-center justify-between gap-2 px-1 shrink-0'>
          <span
            data-cy='attackers-count'
            className={`text-xs font-semibold uppercase tracking-wide ${
              assigned.length >= nodeCount ? 'text-yellow-400' : 'text-destructive'
            }`}
          >
            {t.game.war.attackersPanelTitle
              .replace('{assigned}', String(assigned.length))
              .replace('{total}', String(nodeCount))}
          </span>
          <div className='flex items-center gap-1'>
            {!isWarClosed && (
              <Select
                value={combatFilter}
                onValueChange={(v) => onCombatFilterChange(v as fightStateFilter)}
              >
                <SelectTrigger
                  className='h-7 w-20 text-xs'
                  data-cy='war-combat-filter'
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value='todo'>{t.game.war.combatFilterTodo}</SelectItem>
                  <SelectItem value='done'>{t.game.war.combatFilterDone}</SelectItem>
                  <SelectItem value='all'>{t.game.war.combatFilterAll}</SelectItem>
                </SelectContent>
              </Select>
            )}
            {foldable && (
              <Button
                variant='ghost'
                size='icon'
                onClick={toggleExpandAll}
                title={expandAll ? t.game.war.collapseAllGroups : t.game.war.expandAllGroups}
                aria-label={expandAll ? t.game.war.collapseAllGroups : t.game.war.expandAllGroups}
                data-cy='war-attacker-expand-all'
              >
                {expandAll ? <ChevronsDownUp /> : <ChevronsUpDown />}
              </Button>
            )}
            <PlayerFilterSelect
              players={players}
              value={playerFilter}
              onChange={onPlayerChange}
              dataCy='war-player-filter'
            />
          </div>
        </div>
      )}

      {assigned.length === 0 ? (
        <div className='text-sm text-muted-foreground px-1'>{t.game.war.noAvailableAttackers}</div>
      ) : (
        <div
          className={cn(
            'flex gap-4',
            exporting ? 'flex-row flex-wrap' : 'flex-col overflow-y-auto overflow-x-hidden min-h-0'
          )}
        >
          {groups.map((memberGroup) =>
            playerFilter && memberGroup.pseudo !== playerFilter ? null : (
              <AttackerMemberGroup
                key={memberGroup.pseudo}
                pseudo={memberGroup.pseudo}
                entries={memberGroup.entries}
                assists={assistsByPseudo.get(memberGroup.pseudo) ?? []}
                maxAttackers={maxAttackers}
                combatFilter={combatFilter}
                exporting={exporting}
                foldable={foldable}
                open={
                  !foldable ||
                  exporting ||
                  playerFilter === memberGroup.pseudo ||
                  (toggled[memberGroup.pseudo] ?? (expandAll || myPseudos.has(memberGroup.pseudo)))
                }
                onOpenChange={(open) =>
                  setToggled((prev) => ({ ...prev, [memberGroup.pseudo]: open }))
                }
                onMasteryClick={(gameAccountId) =>
                  setMasteryTarget({ gameAccountId, pseudo: memberGroup.pseudo })
                }
              />
            )
          )}
        </div>
      )}

      {masteryTarget && (
        <MasteryDialog
          open={!!masteryTarget}
          onOpenChange={(open) => {
            if (!open) setMasteryTarget(null)
          }}
          gameAccountId={masteryTarget.gameAccountId}
          pseudo={masteryTarget.pseudo}
          defaultMode='offense'
        />
      )}
    </div>
  )
}
