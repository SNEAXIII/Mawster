'use client'

import { Fragment } from 'react'
import { useI18n } from '@/app/i18n'
import ChampionPortrait from '@/components/champion-portrait'
import { buildAllianceTiles, type ActivePlansByBg } from '../_hooks/use-diversity'

export const DIVERSITY_GRID_CLASS = 'grid grid-cols-[repeat(auto-fill,minmax(72px,1fr))] gap-3'

export default function DiversityAllianceGrid({ plans }: Readonly<{ plans: ActivePlansByBg }>) {
  const { t } = useI18n()
  const tiles = buildAllianceTiles(plans)

  if (tiles.length === 0) {
    return (
      <p
        className='py-8 text-center text-sm text-muted-foreground'
        data-cy='diversity-empty'
      >
        {t.game.defense.diversity.empty}
      </p>
    )
  }

  return (
    <div className={DIVERSITY_GRID_CLASS}>
      {tiles.map((tile) => (
        <div
          key={tile.championId}
          className='flex flex-col items-center gap-1'
          data-cy={`diversity-alliance-tile-${tile.championId}`}
        >
          <ChampionPortrait
            imageUrl={tile.imageUrl}
            name={tile.name}
            championClass={tile.championClass}
            rarity={tile.rarity ?? '7r1'}
            size={56}
          />
          <span
            className='w-full truncate text-center text-xs'
            title={tile.name}
          >
            {tile.name}
          </span>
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
        </div>
      ))}
    </div>
  )
}
