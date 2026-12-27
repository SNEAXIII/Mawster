import { useCallback, useEffect, useRef, useState } from 'react'
import { useI18n } from '@/app/i18n'
import { withToast } from '@/app/lib/with-toast'
import {
  getFightRecords,
  type FightRecordSortField,
  type PaginatedFightRecords,
} from '@/app/services/fight-records'
import { reportNote } from '@/app/services/moderation'
import type { SeasonFormat } from '@/app/services/season'
import type { SortOrder } from '@/app/services/utils'

export interface MatchupFightsQuery {
  allianceId: string
  attackerId: string
  defenderId: string
  seasonFormat: SeasonFormat
  nodeNumber?: number
  excludeWarId?: string
}

const DEFAULT_SORT: FightRecordSortField = 'created_at'

/** The fights the suggested attackers count for one Matchup — keep both filters in step. */
export function useMatchupFights({
  allianceId,
  attackerId,
  defenderId,
  seasonFormat,
  nodeNumber,
  excludeWarId,
}: MatchupFightsQuery) {
  const { t } = useI18n()
  const requestIdRef = useRef(0)
  const [data, setData] = useState<PaginatedFightRecords | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState(false)
  const [page, setPage] = useState(1)
  const [size, setSize] = useState(10)
  const [sortBy, setSortBy] = useState<FightRecordSortField>(DEFAULT_SORT)
  const [sortOrder, setSortOrder] = useState<SortOrder>('desc')
  const [reloadKey, setReloadKey] = useState(0)

  const load = useCallback(async () => {
    const requestId = ++requestIdRef.current
    setLoading(true)
    setError(false)
    try {
      const result = await getFightRecords({
        alliance_id: allianceId,
        champion_id: attackerId,
        defender_champion_id: defenderId,
        season_selector: 'all_seasons',
        season_format: seasonFormat,
        node_number: nodeNumber,
        exclude_war_id: excludeWarId,
        planning_error_only: false,
        assisted: false,
        source: 'all',
        page,
        size,
        sort_by: sortBy,
        sort_order: sortOrder,
      })
      if (requestId === requestIdRef.current) setData(result)
    } catch {
      if (requestId === requestIdRef.current) setError(true)
    } finally {
      if (requestId === requestIdRef.current) setLoading(false)
    }
  }, [
    allianceId,
    attackerId,
    defenderId,
    seasonFormat,
    nodeNumber,
    excludeWarId,
    page,
    size,
    sortBy,
    sortOrder,
  ])

  useEffect(() => {
    void load()
  }, [load, reloadKey])

  const handleSort = (col: FightRecordSortField) => {
    setSortOrder(sortBy === col && sortOrder === 'desc' ? 'asc' : 'desc')
    setSortBy(col)
    setPage(1)
  }

  const handleSizeChange = (value: string) => {
    setSize(Number(value))
    setPage(1)
  }

  const handleReset = () => {
    setSortBy(DEFAULT_SORT)
    setSortOrder('desc')
    setPage(1)
  }

  // A report can push a note past the auto-block threshold. Reload through state, not `load`:
  // the page may have changed while the report was being sent.
  const handleReportNote = async (noteId: string) => {
    const reported = await withToast(
      async () => {
        await reportNote(noteId)
        return true
      },
      {
        success: t.moderation.reportSuccess,
        error: t.moderation.reportError,
        onSuccess: () => setReloadKey((key) => key + 1),
      }
    )
    return reported ?? false
  }

  return {
    data,
    loading,
    error,
    page,
    size,
    sortBy,
    sortOrder,
    canReset: page !== 1 || sortBy !== DEFAULT_SORT || sortOrder !== 'desc',
    setPage,
    handleSort,
    handleSizeChange,
    handleReset,
    handleReportNote,
  }
}
