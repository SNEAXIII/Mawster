'use client'

import { FiList } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { rarityBadgeClass } from '@/app/game/defense/_components/defense-utils'
import { shortenChampionName } from '@/app/services/roster'
import type { SuggestedAttacker, SuggestedPlayer, SupportUse } from '@/app/services/war'
import ChampionPortrait from '@/components/champion-portrait'
import { Button } from '@/components/ui/button'
import {
  compressRanges,
  formatPlayerCopy,
  formatRate,
  formatReferenceFight,
  isChampionAvailable,
} from './suggestion-display'

interface SuggestedAttackerCardProps {
  item: SuggestedAttacker
  showNodeFights: boolean
  onShowFights: () => void
  onSelectPlayer: (player: SuggestedPlayer) => void
}

export default function SuggestedAttackerCard({
  item,
  showNodeFights,
  onShowFights,
  onSelectPlayer,
}: Readonly<SuggestedAttackerCardProps>) {
  const { t } = useI18n()
  const labels = t.game.war.suggestions
  const available = isChampionAvailable(item)
  const cyName = item.champion_name.replaceAll(/\s+/g, '-')
  const reference = item.reference_fight.is_imported
    ? labels.imported
    : formatReferenceFight(item.reference_fight)
  const facts = [
    (item.fight_count === 1 ? labels.recordOne : labels.record)
      .replace('{ko}', String(item.ko_count))
      .replace('{count}', String(item.fight_count)),
    showNodeFights && labels.onThisNode.replace('{count}', String(item.node_fight_count)),
    compressRanges(labels.seasonPrefix, item.seasons),
    compressRanges(labels.tierPrefix, item.tiers),
    reference,
  ].filter(Boolean)

  return (
    <div
      className={cn(
        'flex flex-col gap-2 rounded-lg border p-2',
        available ? 'bg-card' : 'bg-muted/40'
      )}
      data-cy={`suggested-card-${cyName}`}
      data-available={available}
    >
      <div className='flex items-center gap-3'>
        <div className={cn(!available && 'opacity-60 grayscale')}>
          <ChampionPortrait
            imageUrl={item.image_url}
            championClass={item.champion_class}
            name={item.champion_name}
            rarity={item.players[0]?.rarity ?? ''}
            size={48}
            is_saga_attacker={item.is_saga_attacker}
            is_saga_defender={item.is_saga_defender}
            sagaMode='attacker'
          />
        </div>
        <div className='min-w-0 flex-1'>
          <div className={cn('flex items-baseline gap-2', !available && 'text-muted-foreground')}>
            <span className='truncate text-sm font-medium'>
              {shortenChampionName(item.champion_name)}
            </span>
            <span
              className={cn('shrink-0 text-sm font-bold', available && 'text-primary')}
              data-cy={`suggested-rate-${cyName}`}
            >
              {formatRate(item.success_rate)}
            </span>
          </div>
          <p className='text-xs text-muted-foreground'>{facts.join(' · ')}</p>
          <SupportLine
            label={t.game.war.synergy.label}
            uses={item.synergy_carriers}
            dataCy={`suggested-synergies-${cyName}`}
          />
          <SupportLine
            label={t.game.war.prefight.label}
            uses={item.prefights}
            dataCy={`suggested-prefights-${cyName}`}
          />
        </div>
        <Button
          variant='outline'
          size='sm'
          className='shrink-0 px-2 sm:px-3'
          onClick={onShowFights}
          aria-label={labels.viewFights}
          data-cy={`suggested-fights-${cyName}`}
        >
          <FiList />
          <span className='hidden sm:inline'>{labels.viewFights}</span>
        </Button>
      </div>
      {item.players.length === 0 ? (
        <p className='text-xs text-muted-foreground'>{labels.notOwned}</p>
      ) : (
        <div className='flex flex-wrap gap-1.5'>
          {item.players.map((player) => (
            <PlayerButton
              key={player.champion_user_id}
              player={player}
              onSelect={() => onSelectPlayer(player)}
            />
          ))}
        </div>
      )}
    </div>
  )
}

function SupportLine({
  label,
  uses,
  dataCy,
}: Readonly<{ label: string; uses: SupportUse[]; dataCy: string }>) {
  if (uses.length === 0) return null
  return (
    <p
      className='text-xs text-muted-foreground'
      data-cy={dataCy}
    >
      {label}:{' '}
      <span className='text-foreground'>
        {uses.map((u) => `${shortenChampionName(u.champion_name)} ×${u.fight_count}`).join(', ')}
      </span>
    </p>
  )
}

function PlayerButton({
  player,
  onSelect,
}: Readonly<{ player: SuggestedPlayer; onSelect: () => void }>) {
  const { t } = useI18n()
  const labels = t.game.war.suggestions
  const { unavailable_reason: reason, attack_preference: preference } = player
  const tags = [
    player.has_fought && labels.hasFought,
    preference !== 'neutral' && t.roster.attackPreference[preference],
    reason && labels.reasons[reason],
  ].filter(Boolean)

  return (
    <Button
      variant='outline'
      size='sm'
      className='max-w-full gap-1.5 px-2 disabled:border-dashed disabled:bg-transparent disabled:text-muted-foreground disabled:opacity-100'
      disabled={reason !== null}
      onClick={onSelect}
      data-cy={`suggested-player-${player.game_pseudo}`}
    >
      <span className='truncate'>{player.game_pseudo}</span>
      <span
        className={cn('font-mono text-[10px]', reason === null && rarityBadgeClass(player.rarity))}
      >
        {formatPlayerCopy(player)}
      </span>
      {tags.length > 0 && (
        <span className='text-[10px] text-muted-foreground'>{tags.join(' · ')}</span>
      )}
    </Button>
  )
}
