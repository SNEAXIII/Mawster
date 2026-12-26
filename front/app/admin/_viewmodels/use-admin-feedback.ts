'use client'

import { useCallback, useEffect, useState } from 'react'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import { listSeasons, type Season } from '@/app/services/season'
import {
  getAdminFeedback,
  getUnreadFeedbackCount,
  setFeedbackStatus,
  type AdminFeedback,
  type AdminFeedbackFilters,
  type FeedbackStatus,
  type PaginatedFeedback,
} from '@/app/services/feedback'

export type FeedbackFilterKey = 'topic' | 'area' | 'season_id' | 'status'
export type FeedbackFilterValues = Record<FeedbackFilterKey, string>

const EMPTY_FILTERS: FeedbackFilterValues = { topic: '', area: '', season_id: '', status: '' }

export function useUnreadFeedbackCount() {
  const [count, setCount] = useState(0)
  const refresh = useCallback(() => {
    getUnreadFeedbackCount()
      .then(({ count: unread }) => setCount(unread))
      .catch(() => undefined)
  }, [])
  useEffect(refresh, [refresh])
  return { count, refresh }
}

export function useAdminFeedback(onStatusChange: () => void) {
  const { t } = useI18n()
  const [filters, setFilters] = useState<FeedbackFilterValues>(EMPTY_FILTERS)
  const [page, setPage] = useState(1)
  const [size, setSize] = useState(20)
  const [data, setData] = useState<PaginatedFeedback | null>(null)
  const [seasons, setSeasons] = useState<Season[]>([])
  const [error, setError] = useState('')

  const load = useCallback(() => {
    const query: AdminFeedbackFilters = { ...filters, page, size } as AdminFeedbackFilters
    getAdminFeedback(query)
      .then((result) => {
        setData(result)
        setError('')
      })
      .catch(() => setError(t.admin.feedback.loadError))
  }, [filters, page, size, t])

  useEffect(load, [load])
  useEffect(() => {
    listSeasons()
      .then(setSeasons)
      .catch(() => undefined)
  }, [])

  const changeFilters = (patch: Partial<FeedbackFilterValues>) => {
    setFilters((current) => ({ ...current, ...patch }))
    setPage(1)
  }

  const changeStatus = async (item: AdminFeedback, status: FeedbackStatus) => {
    try {
      await setFeedbackStatus(item.id, status)
      load()
      onStatusChange()
    } catch {
      toast.error(t.admin.feedback.updateError)
    }
  }

  return {
    data,
    error,
    seasons,
    filters,
    page,
    size,
    hasFilters: Object.values(filters).some(Boolean),
    changeFilters,
    resetFilters: () => changeFilters(EMPTY_FILTERS),
    setPage,
    changeSize: (value: string) => {
      setSize(Number(value))
      setPage(1)
    },
    changeStatus,
    markRead: (item: AdminFeedback) => item.status === 'sent' && void changeStatus(item, 'read'),
  }
}
