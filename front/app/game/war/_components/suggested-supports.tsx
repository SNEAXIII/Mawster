'use client'

import { useI18n } from '@/app/i18n'
import { shortenChampionName } from '@/app/services/roster'
import type { SuggestedAttacker, SupportUse } from '@/app/services/war'
import ChampionThumbnail from '@/components/champion-thumbnail'

/** The Synergy Carriers and Prefights of the counted fights, with how many fights had each. */
export default function SuggestedSupports({
  item,
  cyName,
}: Readonly<{ item: SuggestedAttacker; cyName: string }>) {
  const { t } = useI18n()
  return (
    <>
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
    </>
  )
}

function SupportLine({
  label,
  uses,
  dataCy,
}: Readonly<{ label: string; uses: SupportUse[]; dataCy: string }>) {
  if (uses.length === 0) return null
  return (
    <div
      className='mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-xs text-muted-foreground'
      data-cy={dataCy}
    >
      {label}:
      {uses.map((use) => (
        <span
          key={use.champion_id}
          className='flex items-center gap-1 text-foreground'
        >
          {/* Decorative: the name is written next to it. */}
          <ChampionThumbnail
            imageUrl={use.image_url}
            name=''
            size={24}
            className='rounded'
          />
          <span>
            {shortenChampionName(use.champion_name)} <b>×{use.fight_count}</b>
          </span>
        </span>
      ))}
    </div>
  )
}
