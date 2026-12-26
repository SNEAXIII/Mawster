'use client'

import { useI18n } from '@/app/i18n'
import type { ActivePlan } from '@/app/services/defense'
import type { CatalogChampion } from '@/app/services/tierlist'
import { buildGroupTiles } from '../_hooks/use-diversity'
import { parseRarity, rarityBadgeClass } from './defense-utils'
import { DIVERSITY_GRID_CLASS, DiversityNoMatch, DiversityTileCard } from './diversity-tile'

/** "R4", or "R5·A2" when ascended — never the signature. */
function groupLabel(rarity: string, ascension: number): string {
  const rank = `R${parseRarity(rarity).rank}`
  return ascension > 0 ? `${rank}·A${ascension}` : rank
}

interface DiversityGroupGridProps {
  catalog: CatalogChampion[]
  active: ActivePlan | undefined
}

export default function DiversityGroupGrid({ catalog, active }: Readonly<DiversityGroupGridProps>) {
  const { t } = useI18n()
  const tiles = buildGroupTiles(catalog, active)

  return (
    <div className='flex flex-col gap-3'>
      {!active?.plan && (
        <p
          className='text-center text-sm text-muted-foreground'
          data-cy='diversity-no-active-plan'
        >
          {t.game.defense.diversity.noActivePlan}
        </p>
      )}
      {tiles.length === 0 ? (
        <DiversityNoMatch />
      ) : (
        <div className={DIVERSITY_GRID_CLASS}>
          {tiles.map((tile) => (
            <DiversityTileCard
              key={tile.championId}
              tile={tile}
              dataCy={`diversity-group-tile-${tile.championId}`}
            >
              {tile.rarity !== null && (
                <span
                  className={`text-[10px] font-semibold ${rarityBadgeClass(tile.rarity)}`}
                  data-cy='diversity-group-label'
                >
                  {groupLabel(tile.rarity, tile.ascension)}
                </span>
              )}
            </DiversityTileCard>
          ))}
        </div>
      )}
    </div>
  )
}
