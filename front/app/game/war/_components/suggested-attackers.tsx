'use client'

import { useState } from 'react'
import { useI18n } from '@/app/i18n'
import { useWar } from '@/app/contexts/war-context'
import { cn } from '@/app/lib/utils'
import { shortenChampionName } from '@/app/services/roster'
import type { AvailableAttacker, SuggestedAttacker, WarPlacement } from '@/app/services/war'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import MatchupFightsDialog from './matchup-fights-dialog'
import SuggestedAttackerCard from './suggested-attacker-card'
import { firstView, toAvailableAttacker } from './suggestion-display'
import type { SuggestedAttackersState } from './use-suggested-attackers'

interface SuggestedAttackersProps {
  suggestions: SuggestedAttackersState
  defender: WarPlacement
  available: AvailableAttacker[]
  onSelect: (attacker: AvailableAttacker) => void
}

export default function SuggestedAttackers({
  suggestions,
  defender,
  available,
  onSelect,
}: Readonly<SuggestedAttackersProps>) {
  const { t } = useI18n()
  const { currentWar } = useWar()
  const labels = t.game.war.suggestions
  const [fightsOf, setFightsOf] = useState<SuggestedAttacker | null>(null)
  const { data, loading, error, allNodes, setAllNodes, showAll, setShowAll } = suggestions

  const errorLine = <p className='text-xs text-destructive'>{labels.error}</p>
  if (!data) return error ? errorLine : null
  if (data.items.length === 0) return null

  const best = firstView(data.items)
  const shown = showAll ? data.items : best

  return (
    <section
      className='flex flex-col gap-2 border-b pb-4'
      data-cy='suggested-attackers'
    >
      <div className='flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-1'>
        <h3 className='text-sm font-semibold'>
          {labels.title
            .replace('{defender}', shortenChampionName(defender.champion_name))
            .replace('{node}', String(defender.node_number))}
        </h3>
        {!data.is_fallback && (
          <label className='flex items-center gap-2 text-xs'>
            <Switch
              checked={allNodes}
              onCheckedChange={setAllNodes}
              data-cy='suggested-toggle-all-nodes'
            />
            {labels.otherNodes}
          </label>
        )}
      </div>
      {data.is_fallback && (
        <p
          className='px-1 text-xs text-muted-foreground'
          data-cy='suggested-fallback'
        >
          {labels.fallback}
        </p>
      )}
      {error ? (
        errorLine
      ) : (
        <div
          className={cn('flex flex-col gap-2 transition-opacity', loading && 'opacity-60')}
          aria-busy={loading}
        >
          {best.length === 0 && (
            <p className='px-1 text-xs text-muted-foreground'>{labels.noneAboveThreshold}</p>
          )}
          {shown.map((item) => (
            <SuggestedAttackerCard
              key={item.champion_id}
              item={item}
              showNodeFights={data.all_nodes && !data.is_fallback}
              onShowFights={() => setFightsOf(item)}
              onSelectPlayer={(player) =>
                onSelect(
                  available.find((a) => a.champion_user_id === player.champion_user_id) ??
                    toAvailableAttacker(item, player)
                )
              }
            />
          ))}
          {shown.length < data.items.length && (
            <Button
              variant='ghost'
              size='sm'
              className='self-center'
              onClick={() => setShowAll(true)}
              data-cy='suggested-show-more'
            >
              {labels.showMore.replace('{count}', String(data.items.length - shown.length))}
            </Button>
          )}
        </div>
      )}
      {fightsOf && currentWar && (
        <MatchupFightsDialog
          open
          onClose={() => setFightsOf(null)}
          allianceId={currentWar.alliance_id}
          attacker={fightsOf}
          defender={defender}
          seasonFormat={currentWar.format}
          nodeNumber={data.all_nodes ? undefined : defender.node_number}
          warId={currentWar.id}
        />
      )}
    </section>
  )
}
