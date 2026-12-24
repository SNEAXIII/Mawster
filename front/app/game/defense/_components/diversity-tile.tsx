'use client'

import type { ReactNode } from 'react'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import ChampionPortrait from '@/components/champion-portrait'
import { shortenChampionName } from '@/app/services/roster'
import type { DiversityTile } from '../_hooks/use-diversity'

export const DIVERSITY_GRID_CLASS = 'grid grid-cols-[repeat(auto-fill,minmax(64px,1fr))] gap-2'

interface DiversityTileCardProps {
  tile: DiversityTile
  dataCy: string
  /** Badge or label, shown only on a placed tile */
  children?: ReactNode
}

/** A catalog Champion: in colour when placed, greyed with no extra otherwise. */
export function DiversityTileCard({ tile, dataCy, children }: Readonly<DiversityTileCardProps>) {
  return (
    <div
      className='flex min-w-0 flex-col items-center gap-0.5'
      data-cy={dataCy}
      data-placed={tile.placed ? 'true' : 'false'}
    >
      <div className={cn(!tile.placed && 'opacity-40 grayscale')}>
        <ChampionPortrait
          imageUrl={tile.imageUrl}
          name={tile.name}
          championClass={tile.championClass}
          rarity={tile.rarity ?? '7r1'}
          size={56}
          ascension={tile.ascension}
        />
      </div>
      <span
        className={cn(
          'w-full truncate text-center text-[11px]',
          !tile.placed && 'text-muted-foreground'
        )}
      >
        {shortenChampionName(tile.name)}
      </span>
      {tile.placed && children}
    </div>
  )
}

/** Shown when the search leaves no Champion. */
export function DiversityNoMatch() {
  const { t } = useI18n()
  return (
    <p
      className='py-8 text-center text-sm text-muted-foreground'
      data-cy='diversity-empty'
    >
      {t.game.defense.diversity.noMatch}
    </p>
  )
}
