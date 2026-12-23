'use client'

import { Fragment } from 'react'
import type { CatalogChampion } from '@/app/services/tierlist'
import { buildAllianceTiles, type ActivePlansByBg } from '../_hooks/use-diversity'
import { DIVERSITY_GRID_CLASS, DiversityNoMatch, DiversityTileCard } from './diversity-tile'

interface DiversityAllianceGridProps {
  catalog: CatalogChampion[]
  plans: ActivePlansByBg
}

export default function DiversityAllianceGrid({
  catalog,
  plans,
}: Readonly<DiversityAllianceGridProps>) {
  const tiles = buildAllianceTiles(catalog, plans)
  if (tiles.length === 0) return <DiversityNoMatch />

  return (
    <div className={DIVERSITY_GRID_CLASS}>
      {tiles.map((tile) => (
        <DiversityTileCard
          key={tile.championId}
          tile={tile}
          dataCy={`diversity-alliance-tile-${tile.championId}`}
        >
          <div className='flex items-center gap-0.5 text-[10px] font-semibold'>
            {tile.battlegroups.map((bg, i) => (
              <Fragment key={bg}>
                {i > 0 && (
                  <span
                    className='text-muted-foreground'
                    aria-hidden
                  >
                    ·
                  </span>
                )}
                <span
                  className='rounded bg-muted px-1 text-foreground'
                  data-cy={`diversity-bg-badge-${bg}`}
                >
                  {bg}
                </span>
              </Fragment>
            ))}
          </div>
        </DiversityTileCard>
      ))}
    </div>
  )
}
