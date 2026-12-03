import { describe, expect, it } from 'vitest'
import { daysSince, splitByActivity } from '@/app/lib/alliance-activity'
import type { AllianceSnapshotStat } from '@/app/services/fight-records'

const NOW = new Date('2026-12-01T12:00:00').getTime()
const daysAgo = (n: number) => new Date(NOW - n * 86_400_000).toISOString().slice(0, 19)
const stat = (name: string, last_war_at: string | null): AllianceSnapshotStat => ({
  alliance_id: name,
  alliance_name: name,
  created_at: '2026-01-01T00:00:00',
  war_count: 0,
  last_war_at,
})

describe('daysSince', () => {
  it('counts whole days elapsed', () => {
    expect(daysSince(daysAgo(3), NOW)).toBe(3)
  })

  it('never goes below zero for a date slightly in the future', () => {
    expect(daysSince(new Date(NOW + 3_600_000).toISOString(), NOW)).toBe(0)
  })
})

describe('splitByActivity', () => {
  it('keeps the 21-day boundary active and folds older or war-less alliances', () => {
    const { active, outdated } = splitByActivity(
      [
        stat('none', null),
        stat('old', daysAgo(22)),
        stat('edge', daysAgo(21)),
        stat('fresh', daysAgo(1)),
      ],
      NOW
    )
    expect(active.map((s) => s.alliance_name)).toEqual(['fresh', 'edge'])
    expect(outdated.map((s) => s.alliance_name)).toEqual(['old', 'none'])
  })
})
