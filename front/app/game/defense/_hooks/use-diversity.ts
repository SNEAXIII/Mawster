'use client'

import { useLayoutEffect, useState } from 'react'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import { getActivePlan, type ActivePlan, type DefensePlanNode } from '@/app/services/defense'
import { fetchCatalog, type CatalogChampion } from '@/app/services/tierlist'

export const DIVERSITY_BATTLEGROUPS = [1, 2, 3] as const

/** Active plans keyed by Battlegroup number. */
export type ActivePlansByBg = Partial<Record<number, ActivePlan>>

/** One catalog Champion, placed or greyed. */
export interface DiversityTile {
  championId: string
  name: string
  championClass: string
  imageUrl: string | null
  placed: boolean
  /** Rarity of the placement shown, for the frame and the label */
  rarity: string | null
  ascension: number
  /** Battlegroups holding the Champion — Alliance mode only */
  battlegroups: number[]
}

function placedNodes(active: ActivePlan | undefined): DefensePlanNode[] {
  return (active?.plan?.nodes ?? []).filter((node) => Boolean(node.champion_id))
}

function catalogTile(champion: CatalogChampion): DiversityTile {
  return {
    championId: champion.id,
    name: champion.name,
    championClass: champion.champion_class,
    imageUrl: champion.image_url,
    placed: false,
    rarity: null,
    ascension: 0,
    battlegroups: [],
  }
}

function byName(a: { name: string }, b: { name: string }): number {
  return a.name.localeCompare(b.name)
}

/** Case-insensitive match on the Champion's name or alias; a blank query keeps everyone. */
export function filterCatalog(catalog: CatalogChampion[], search: string): CatalogChampion[] {
  const query = search.trim().toLowerCase()
  if (!query) return catalog
  return catalog.filter(
    (champion) =>
      champion.name.toLowerCase().includes(query) ||
      (champion.alias ?? '').toLowerCase().includes(query)
  )
}

/** Every catalog Champion, placed when it sits on any Active Plan, with the Battlegroups holding it. */
export function buildAllianceTiles(
  catalog: CatalogChampion[],
  plans: ActivePlansByBg
): DiversityTile[] {
  const tiles = new Map(catalog.map((champion) => [champion.id, catalogTile(champion)]))
  for (const bg of DIVERSITY_BATTLEGROUPS) {
    for (const node of placedNodes(plans[bg])) {
      const tile = tiles.get(node.champion_id)
      if (!tile) continue
      if (!tile.placed) Object.assign(tile, { placed: true, rarity: node.rarity })
      if (!tile.battlegroups.includes(bg)) tile.battlegroups.push(bg)
    }
  }
  return [...tiles.values()].sort(byName)
}

/** Every catalog Champion, placed when it sits on this Battlegroup's plan (lowest node wins). */
export function buildGroupTiles(
  catalog: CatalogChampion[],
  active: ActivePlan | undefined
): DiversityTile[] {
  const tiles = new Map(catalog.map((champion) => [champion.id, catalogTile(champion)]))
  const nodes = placedNodes(active).sort((a, b) => a.node_number - b.node_number)
  for (const node of nodes) {
    const tile = tiles.get(node.champion_id)
    if (!tile || tile.placed) continue
    Object.assign(tile, { placed: true, rarity: node.rarity, ascension: node.ascension })
  }
  return [...tiles.values()].sort(byName)
}

/** Loads the catalog and the three Active Plans each time the dialog opens; never polls. */
export function useDiversity(allianceId: string, open: boolean) {
  const { t } = useI18n()
  const [plans, setPlans] = useState<ActivePlansByBg>({})
  const [catalog, setCatalog] = useState<CatalogChampion[]>([])
  const [loading, setLoading] = useState(false)

  // Layout effect: `loading` must flip before paint, or the empty state flashes on open.
  useLayoutEffect(() => {
    if (!open || !allianceId) return
    let stale = false
    setPlans({})
    setLoading(true)
    Promise.all([
      fetchCatalog(),
      Promise.all(DIVERSITY_BATTLEGROUPS.map((bg) => getActivePlan(allianceId, bg))),
    ])
      .then(([catalogResponse, results]) => {
        if (stale) return
        const next: ActivePlansByBg = {}
        DIVERSITY_BATTLEGROUPS.forEach((bg, i) => {
          next[bg] = results[i]
        })
        setCatalog(catalogResponse.champions)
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

  return { loading, plans, catalog }
}
