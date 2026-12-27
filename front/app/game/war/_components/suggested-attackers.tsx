'use client'

import { useState } from 'react'
import { ChevronRight } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { useWar } from '@/app/contexts/war-context'
import { matchesSearch } from '@/app/lib/search'
import { cn } from '@/app/lib/utils'
import { shortenChampionName } from '@/app/services/roster'
import type { AvailableAttacker, SuggestedAttacker, WarPlacement } from '@/app/services/war'
import { Button } from '@/components/ui/button'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { Switch } from '@/components/ui/switch'
import MatchupFightsDialog from './matchup-fights-dialog'
import SuggestedAttackerCard from './suggested-attacker-card'
import { firstView, toAvailableAttacker } from './suggestion-display'
import type { SuggestedAttackersState } from './use-suggested-attackers'

interface SuggestedAttackersProps {
  suggestions: SuggestedAttackersState
  defender: WarPlacement
  available: AvailableAttacker[]
  search: string
  onSelect: (attacker: AvailableAttacker) => void
}

export default function SuggestedAttackers({
  suggestions,
  defender,
  available,
  search,
  onSelect,
}: Readonly<SuggestedAttackersProps>) {
  const { t } = useI18n()
  const { currentWar } = useWar()
  const labels = t.game.war.suggestions
  const [fightsOf, setFightsOf] = useState<SuggestedAttacker | null>(null)
  const { data, loading, error, allNodes, setAllNodes, showAll, setShowAll } = suggestions
  const { folded, setFolded } = suggestions

  const errorLine = <p className='text-xs text-destructive'>{labels.error}</p>
  if (!data) return error ? errorLine : null
  if (data.items.length === 0)
    return (
      <p
        className='border-b px-1 pb-4 text-xs text-muted-foreground'
        data-cy='suggested-empty'
      >
        {labels.empty}
      </p>
    )

  const items = data.items.filter((i) => matchesSearch(search, i.champion_name, i.champion_alias))
  if (items.length === 0) return null

  // Someone looking for a champion wants its result, however low it ranks.
  const searching = search.trim() !== ''
  const shown = showAll || searching ? items : firstView(items)

  return (
    <Collapsible
      open={!folded}
      onOpenChange={(open) => setFolded(!open)}
      className='flex flex-col gap-2 border-b pb-4'
      data-cy='suggested-attackers'
    >
      <div className='flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-1'>
        <h3 className='text-sm font-semibold'>
          <CollapsibleTrigger
            className='flex items-center gap-1.5 text-left transition-colors hover:text-primary'
            data-cy='suggested-fold'
          >
            <ChevronRight
              className={cn('h-4 w-4 shrink-0 transition-transform', !folded && 'rotate-90')}
            />
            {labels.title
              .replace('{defender}', shortenChampionName(defender.champion_name))
              .replace('{node}', String(defender.node_number))}
          </CollapsibleTrigger>
        </h3>
        {!folded && !data.is_fallback && (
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
      <CollapsibleContent className='flex flex-col gap-2'>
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
            {!searching && firstView(items).length === 0 && (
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
            {shown.length < items.length && (
              <Button
                variant='ghost'
                size='sm'
                className='self-center'
                onClick={() => setShowAll(true)}
                data-cy='suggested-show-more'
              >
                {labels.showMore.replace('{count}', String(items.length - shown.length))}
              </Button>
            )}
          </div>
        )}
      </CollapsibleContent>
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
    </Collapsible>
  )
}
