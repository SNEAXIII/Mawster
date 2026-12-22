'use client'

import { useI18n } from '@/app/i18n'
import ChampionPortrait from '@/components/champion-portrait'
import type { ActivePlan } from '@/app/services/defense'
import { buildGroupTiles } from '../_hooks/use-diversity'
import { parseRarity, rarityBadgeClass } from './defense-utils'
import { DIVERSITY_GRID_CLASS } from './diversity-alliance-grid'

/** "R4", or "R5·A2" when ascended — never the signature. */
function groupLabel(rarity: string, ascension: number): string {
  const rank = `R${parseRarity(rarity).rank}`
  return ascension > 0 ? `${rank}·A${ascension}` : rank
}

export default function DiversityGroupGrid({
  active,
}: Readonly<{ active: ActivePlan | undefined }>) {
  const { t } = useI18n()

  if (!active?.plan) {
    return (
      <p
        className='py-8 text-center text-sm text-muted-foreground'
        data-cy='diversity-no-active-plan'
      >
        {t.game.defense.diversity.noActivePlan}
      </p>
    )
  }

  return (
    <div className={DIVERSITY_GRID_CLASS}>
      {buildGroupTiles(active).map((node) => (
        <div
          key={node.node_number}
          className='flex flex-col items-center gap-1'
          data-cy={`diversity-group-tile-${node.node_number}`}
        >
          <ChampionPortrait
            imageUrl={node.champion_image_url}
            name={node.champion_name}
            championClass={node.champion_class}
            rarity={node.rarity ?? '7r1'}
            size={56}
            ascension={node.ascension}
          />
          <span
            className='w-full truncate text-center text-xs'
            title={node.champion_name}
          >
            {node.champion_name}
          </span>
          {node.rarity !== null && (
            <span
              className={`text-xs font-semibold ${rarityBadgeClass(node.rarity)}`}
              data-cy='diversity-group-label'
            >
              {groupLabel(node.rarity, node.ascension)}
            </span>
          )}
        </div>
      ))}
    </div>
  )
}
