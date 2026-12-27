import type { MatchupReferenceFight, SuggestedAttacker, SuggestedPlayer } from '@/app/services/war'

const MIN_RATE = 70
const MAX_AVAILABLE = 5

export const isChampionAvailable = (item: SuggestedAttacker) =>
  item.players.some((p) => p.unavailable_reason === null)

/** The best available champions; the greyed ones met on the way are shown without using a slot. */
export function firstView(items: SuggestedAttacker[]): SuggestedAttacker[] {
  const shown: SuggestedAttacker[] = []
  let available = 0
  for (const item of items) {
    if (available === MAX_AVAILABLE) break
    if (item.success_rate < MIN_RATE) continue
    shown.push(item)
    if (isChampionAvailable(item)) available++
  }
  return shown
}

/** `[62, 65, 66, 67]` → `S62, S65-67`. Expects sorted, distinct numbers. */
export function compressRanges(prefix: string, numbers: number[]): string {
  const ranges: [number, number][] = []
  for (const n of numbers) {
    const last = ranges.at(-1)
    if (last && n === last[1] + 1) last[1] = n
    else ranges.push([n, n])
  }
  return ranges
    .map(([from, to]) => (from === to ? `${prefix}${from}` : `${prefix}${from}-${to}`))
    .join(', ')
}

/** Rounded down, so only a perfect record shows 100 %. */
export const formatRate = (rate: number) => `${Math.floor(rate)} %`

function copyLabel(stars: number | null, rank: number | null, ascension: number | null) {
  if (stars === null || rank === null) return null
  const base = `${stars}r${rank}`
  return ascension ? `${base}a${ascension}` : base
}

/** Stars included, unlike `rarityLabel`: they come first when ranking the Players. */
export const formatPlayerCopy = ({ rarity, ascension }: SuggestedPlayer) =>
  ascension ? `${rarity}a${ascension}` : rarity

/** `7r5a3 vs 7r5`, or null when a rank is unknown, as on an import. */
export function formatReferenceFight(fight: MatchupReferenceFight): string | null {
  const attacker = copyLabel(fight.attacker_stars, fight.attacker_rank, fight.attacker_ascension)
  const defender = copyLabel(fight.defender_stars, fight.defender_rank, fight.defender_ascension)
  return attacker && defender ? `${attacker} vs ${defender}` : null
}
