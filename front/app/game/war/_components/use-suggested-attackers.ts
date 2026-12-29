import { useEffect, useMemo, useState } from 'react'
import { useWar } from '@/app/contexts/war-context'
import { getSuggestedAttackers, type SuggestedAttackersResponse } from '@/app/services/war'

export type SuggestedAttackersState = ReturnType<typeof useSuggestedAttackers>

/** Suggestions for the node on screen. Closing, or a new node or defender, drops everything. */
export function useSuggestedAttackers(
  open: boolean,
  nodeNumber: number,
  defenderId: string | undefined
) {
  const enabled = open && defenderId !== undefined
  const { selectedAllianceId, activeWarId, selectedBg } = useWar()
  const [allNodes, setAllNodes] = useState(false)
  const [showAll, setShowAll] = useState(false)
  // Left out of the reset below: folded stays folded from one node to the next.
  const [folded, setFolded] = useState(false)
  const [data, setData] = useState<SuggestedAttackersResponse | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState(false)

  useEffect(() => {
    if (!enabled) return
    return () => {
      setAllNodes(false)
      setShowAll(false)
      setData(null)
      setError(false)
    }
  }, [enabled, selectedAllianceId, activeWarId, selectedBg, nodeNumber, defenderId])

  useEffect(() => {
    if (!enabled) return
    let stale = false
    const load = async () => {
      setLoading(true)
      setError(false)
      try {
        const result = await getSuggestedAttackers(
          selectedAllianceId,
          activeWarId,
          selectedBg,
          nodeNumber,
          allNodes
        )
        if (!stale) setData(result)
      } catch {
        if (!stale) setError(true)
      } finally {
        if (!stale) setLoading(false)
      }
    }
    void load()
    return () => {
      stale = true
    }
  }, [enabled, selectedAllianceId, activeWarId, selectedBg, nodeNumber, defenderId, allNodes])

  // After a failed toggle, `data` still holds the other scope: its rates would mislead.
  const rates = useMemo(
    () => new Map(error ? [] : data?.items.map((i) => [i.champion_id, i.success_rate])),
    [data, error]
  )

  return {
    data,
    loading,
    error,
    rates,
    allNodes,
    setAllNodes,
    showAll,
    setShowAll,
    folded,
    setFolded,
  }
}
