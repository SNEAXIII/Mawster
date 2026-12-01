'use client'

import { useCallback, useEffect, useMemo, useState } from 'react'
import { useI18n } from '@/app/i18n'
import {
  forceSnapshotWars,
  getSnapshotStats,
  type AllianceSnapshotStat,
} from '@/app/services/fight-records'

const OUTDATED_AFTER_DAYS = 21
const DAY_MS = 86_400_000

export const daysSince = (date: string): number =>
  Math.max(0, Math.floor((Date.now() - new Date(date).getTime()) / DAY_MS))

const lastWarTime = (s: AllianceSnapshotStat): number =>
  s.last_war_at ? new Date(s.last_war_at).getTime() : 0

const byLastWarDesc = (a: AllianceSnapshotStat, b: AllianceSnapshotStat): number =>
  lastWarTime(b) - lastWarTime(a)

export function useSnapshotStatsViewModel() {
  const { t } = useI18n()
  const [stats, setStats] = useState<AllianceSnapshotStat[]>([])
  const [loading, setLoading] = useState(false)
  const [refreshResult, setRefreshResult] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const load = useCallback(async () => {
    setError(null)
    try {
      setStats(await getSnapshotStats())
    } catch {
      setError(t.admin.knowledgeBase.loadError)
    }
  }, [t])

  useEffect(() => {
    void load()
  }, [load])

  const handleRefresh = async () => {
    setLoading(true)
    setRefreshResult(null)
    setError(null)
    try {
      const result = await forceSnapshotWars()
      setRefreshResult(
        t.admin.knowledgeBase.refreshResult
          .replace('{{count}}', String(result.snapshotted))
          .replace('{{skipped}}', String(result.skipped))
      )
      await load()
    } catch {
      setError(t.admin.knowledgeBase.refreshError)
    } finally {
      setLoading(false)
    }
  }

  const { active, outdated } = useMemo(() => {
    const sorted = [...stats].sort(byLastWarDesc)
    const isActive = (s: AllianceSnapshotStat) =>
      s.last_war_at !== null && daysSince(s.last_war_at) <= OUTDATED_AFTER_DAYS
    return { active: sorted.filter(isActive), outdated: sorted.filter((s) => !isActive(s)) }
  }, [stats])

  return { stats, active, outdated, loading, refreshResult, error, handleRefresh }
}
