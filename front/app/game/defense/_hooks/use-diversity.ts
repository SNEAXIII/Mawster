'use client'

import { useLayoutEffect, useState } from 'react'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import { getActivePlan, type ActivePlan, type DefensePlanNode } from '@/app/services/defense'

export const DIVERSITY_BATTLEGROUPS = [1, 2, 3] as const

/** Active plans keyed by Battlegroup number. */
export type ActivePlansByBg = Partial<Record<number, ActivePlan>>

export interface DiversityAllianceTile {
  championId: string
  name: string
  championClass: string
  imageUrl: string | null
  /** Rarity of the first placement, for the portrait frame */
  rarity: string | null
  battlegroups: number[]
}

function placedNodes(active: ActivePlan | undefined): DefensePlanNode[] {
  return (active?.plan?.nodes ?? []).filter((node) => Boolean(node.champion_id))
}

/** One tile per distinct Champion across the Active Plans, with the Battlegroups holding it. */
export function buildAllianceTiles(plans: ActivePlansByBg): DiversityAllianceTile[] {
  const tiles = new Map<string, DiversityAllianceTile>()
  for (const bg of DIVERSITY_BATTLEGROUPS) {
    for (const node of placedNodes(plans[bg])) {
      const tile = tiles.get(node.champion_id)
      if (!tile) {
        tiles.set(node.champion_id, {
          championId: node.champion_id,
          name: node.champion_name,
          championClass: node.champion_class,
          imageUrl: node.champion_image_url,
          rarity: node.rarity,
          battlegroups: [bg],
        })
      } else if (!tile.battlegroups.includes(bg)) {
        tile.battlegroups.push(bg)
      }
    }
  }
  return [...tiles.values()].sort((a, b) => a.name.localeCompare(b.name))
}

/** The Battlegroup's placements carrying a Champion, one per node. */
export function buildGroupTiles(active: ActivePlan | undefined): DefensePlanNode[] {
  return placedNodes(active).sort((a, b) => a.champion_name.localeCompare(b.champion_name))
}

/** Loads the three Active Plans each time the dialog opens; never polls. */
export function useDiversity(allianceId: string, open: boolean) {
  const { t } = useI18n()
  const [plans, setPlans] = useState<ActivePlansByBg>({})
  const [loading, setLoading] = useState(false)

  // Layout effect: `loading` must flip before paint, or the empty state flashes on open.
  useLayoutEffect(() => {
    if (!open || !allianceId) return
    let stale = false
    setPlans({})
    setLoading(true)
    Promise.all(DIVERSITY_BATTLEGROUPS.map((bg) => getActivePlan(allianceId, bg)))
      .then((results) => {
        if (stale) return
        const next: ActivePlansByBg = {}
        DIVERSITY_BATTLEGROUPS.forEach((bg, i) => {
          next[bg] = results[i]
        })
        setPlans(next)
      })
      .catch(() => {
        if (!stale) toast.error(t.game.defense.loadError)
      })
      .finally(() => {
        if (!stale) setLoading(false)
      })
    return () => {
      stale = true
    }
  }, [open, allianceId, t])

  return { loading, plans }
}
