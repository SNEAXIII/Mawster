import type { AllianceSnapshotStat } from '@/app/services/fight-records'

export const OUTDATED_AFTER_DAYS = 21
const DAY_MS = 86_400_000

export const daysSince = (date: string, now = Date.now()): number =>
  Math.max(0, Math.floor((now - new Date(date).getTime()) / DAY_MS))

export function splitByActivity(stats: AllianceSnapshotStat[], now = Date.now()) {
  const sorted = stats.toSorted((a, b) => (b.last_war_at ?? '').localeCompare(a.last_war_at ?? ''))
  const isActive = (s: AllianceSnapshotStat) =>
    s.last_war_at !== null && daysSince(s.last_war_at, now) <= OUTDATED_AFTER_DAYS
  return { active: sorted.filter(isActive), outdated: sorted.filter((s) => !isActive(s)) }
}
