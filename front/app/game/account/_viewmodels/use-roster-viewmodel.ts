'use client'

import { useCallback, useEffect, useMemo, useState } from 'react'
import { useSession } from 'next-auth/react'
import { redirect } from 'next/navigation'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import { useTabParam } from '@/hooks/use-tab-param'
import { useGameAccounts } from '@/app/contexts/game-accounts-context'
import {
  getRoster,
  deleteRosterEntry,
  type RosterEntry,
  type AttackPreference,
  RARITIES,
  RARITY_LABELS,
  upgradeChampionRank,
  getNextRarity,
  setAttackPreference,
  ascendChampion,
} from '@/app/services/roster'
import { statusOf } from '@/app/services/utils'
import {
  getMasteries,
  saveMasteries,
  type MasteryEntry,
  type MasteryUpsertItem,
} from '@/app/services/masteries'
import {
  type RosterFilters,
  EMPTY_FILTERS,
  applyRosterFilters,
  isFilterActive,
} from '@/components/roster/roster-filters'

export enum RosterTab {
  Roster = 'roster',
  Mastery = 'mastery',
  Accounts = 'manage',
}

const ROSTER_TABS = Object.values(RosterTab)

export function useRosterViewModel() {
  const { status: authStatus } = useSession()
  const { t } = useI18n()

  const { accounts, loading: loadingAccounts, loadError: accountsLoadError } = useGameAccounts()
  const [selectedAccountId, setSelectedAccountId] = useState<string | null>(null)

  const [activeTab, setActiveTab] = useTabParam(ROSTER_TABS, RosterTab.Roster)

  const [masteries, setMasteries] = useState<MasteryEntry[]>([])
  const [masteryForm, setMasteryForm] = useState<MasteryUpsertItem[]>([])
  const [loadingMasteries, setLoadingMasteries] = useState(false)
  const [savingMasteries, setSavingMasteries] = useState(false)

  const [roster, setRoster] = useState<RosterEntry[]>([])
  const [loadingRoster, setLoadingRoster] = useState(false)
  const [showAddForm, setShowAddForm] = useState(false)
  const [editEntry, setEditEntry] = useState<RosterEntry | null>(null)
  const [deleteTarget, setDeleteTarget] = useState<RosterEntry | null>(null)
  const [upgradeTarget, setUpgradeTarget] = useState<RosterEntry | null>(null)
  const [ascendTarget, setAscendTarget] = useState<RosterEntry | null>(null)
  const [upgradeRefreshKey, setUpgradeRefreshKey] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [filters, setFilters] = useState<RosterFilters>(EMPTY_FILTERS)

  useEffect(() => {
    if (authStatus === 'unauthenticated') redirect('/login')
  }, [authStatus])

  // Keeps the selection valid as the shared account list changes under it.
  useEffect(() => {
    if (loadingAccounts) return
    setSelectedAccountId((current) => {
      if (current && accounts.some((a) => a.id === current)) return current
      return accounts.find((a) => a.is_primary)?.id ?? accounts[0]?.id ?? null
    })
    if (accounts.length === 0) setActiveTab(RosterTab.Accounts)
    // oxlint-disable-next-line react/exhaustive-deps
  }, [accounts, loadingAccounts])

  useEffect(() => {
    if (accountsLoadError) setError(t.roster.errors.loadAccounts)
  }, [accountsLoadError, t])

  useEffect(() => {
    setFilters(EMPTY_FILTERS)
    if (!selectedAccountId) {
      setRoster([])
      return
    }
    setLoadingRoster(true)
    getRoster(selectedAccountId)
      .then(setRoster)
      .catch(() => setError(t.roster.errors.loadRoster))
      .finally(() => setLoadingRoster(false))
    // oxlint-disable-next-line react/exhaustive-deps
  }, [selectedAccountId])

  const updateMasteryField = useCallback(
    (
      masteryId: string,
      field: 'unlocked' | 'attack' | 'defense',
      value: number,
      masteryMaxValue: number
    ) => {
      if (value < 0) return
      setMasteryForm((prev) => {
        const current = prev.find((item) => item.mastery_id === masteryId)
        const maxValue = field === 'unlocked' ? masteryMaxValue : (current?.unlocked ?? 0)
        const clamped = Math.min(value, maxValue)
        return prev.map((item) => {
          if (item.mastery_id !== masteryId) return item
          if (field === 'unlocked') {
            return {
              ...item,
              unlocked: clamped,
              attack: Math.min(item.attack, clamped),
              defense: Math.min(item.defense, clamped),
            }
          }
          return { ...item, [field]: clamped }
        })
      })
    },
    []
  )

  const fetchMasteries = useCallback(async (accountId: string) => {
    setLoadingMasteries(true)
    try {
      const data = await getMasteries(accountId)
      setMasteries(data)
      setMasteryForm(
        data.map((m) => ({
          mastery_id: m.mastery_id,
          unlocked: m.unlocked,
          attack: m.attack,
          defense: m.defense,
        }))
      )
    } catch {
      toast.error(t.mastery.saveError)
    } finally {
      setLoadingMasteries(false)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [])

  const handleSaveMasteries = useCallback(async () => {
    if (!selectedAccountId) return
    setSavingMasteries(true)
    try {
      const updated = await saveMasteries(selectedAccountId, masteryForm)
      setMasteries(updated)
      toast.success(t.mastery.saveSuccess)
    } catch (e: unknown) {
      toast.error(e instanceof Error ? e.message : t.mastery.saveError)
    } finally {
      setSavingMasteries(false)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [selectedAccountId, masteryForm])

  const handleFormSuccess = useCallback((updated: RosterEntry[]) => {
    setRoster(updated)
    setUpgradeRefreshKey((k) => k + 1)
  }, [])

  const confirmDelete = useCallback(async () => {
    if (!deleteTarget || !selectedAccountId) return
    const name = deleteTarget.champion_name
    try {
      await deleteRosterEntry(deleteTarget.id)
      setRoster(await getRoster(selectedAccountId))
      toast.success(t.roster.removeSuccess.replace('{name}', name))
    } catch (e: unknown) {
      const msg =
        statusOf(e) === 409
          ? t.roster.errors.deleteUsedInWar
          : (e as Error).message || t.roster.errors.deleteError
      toast.error(msg)
      setError(msg)
    } finally {
      setDeleteTarget(null)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [deleteTarget, selectedAccountId])

  const startEditEntry = useCallback((entry: RosterEntry) => {
    setEditEntry(entry)
    setShowAddForm(true)
  }, [])

  const confirmUpgrade = useCallback(async () => {
    if (!upgradeTarget || !selectedAccountId) return
    const nextRarity = getNextRarity(upgradeTarget.rarity)
    if (!nextRarity) return
    try {
      await upgradeChampionRank(upgradeTarget.id)
      setRoster(await getRoster(selectedAccountId))
      setUpgradeRefreshKey((k) => k + 1)
      toast.success(
        t.roster.upgradeSuccess
          .replace('{name}', upgradeTarget.champion_name)
          .replace('{rarity}', RARITY_LABELS[nextRarity] ?? nextRarity)
      )
    } catch (e: unknown) {
      toast.error((e as Error).message || t.roster.errors.upgradeError)
    } finally {
      setUpgradeTarget(null)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [upgradeTarget, selectedAccountId])

  const handleSetAttackPreference = useCallback(
    async (entry: RosterEntry, attackPreference: AttackPreference) => {
      try {
        const updated = await setAttackPreference(entry.id, attackPreference)
        setRoster((prev) =>
          prev.map((e) =>
            e.id === entry.id ? { ...e, attack_preference: updated.attack_preference } : e
          )
        )
      } catch (e: unknown) {
        toast.error((e as Error).message || t.roster.attackPreference.error)
      }
    },
    [t]
  )

  const confirmAscend = useCallback(async () => {
    if (!ascendTarget || !selectedAccountId) return
    try {
      await ascendChampion(ascendTarget.id)
      setRoster(await getRoster(selectedAccountId))
      toast.success(t.roster.ascendSuccess.replace('{name}', ascendTarget.champion_name))
    } catch (e: unknown) {
      toast.error((e as Error).message || t.roster.ascendError)
    } finally {
      setAscendTarget(null)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [ascendTarget, selectedAccountId])

  const filteredRoster = useMemo(() => applyRosterFilters(roster, filters), [roster, filters])

  const availableClasses = useMemo(
    () =>
      Array.from(new Set(roster.map((r) => r.champion_class))).sort((a, b) => a.localeCompare(b)),
    [roster]
  )

  const groupedRoster = useMemo(() => {
    const groups: Record<string, RosterEntry[]> = {}
    for (const rarity of [...RARITIES].reverse()) {
      const entries = filteredRoster.filter((r) => r.rarity === rarity)
      if (entries.length > 0) groups[rarity] = entries
    }
    return Object.entries(groups)
  }, [filteredRoster])

  const setFilterPatch = useCallback(
    (patch: Partial<RosterFilters>) => setFilters((prev) => ({ ...prev, ...patch })),
    []
  )
  const resetFilters = useCallback(() => setFilters(EMPTY_FILTERS), [])

  useEffect(() => {
    if (activeTab === RosterTab.Mastery && selectedAccountId) {
      void fetchMasteries(selectedAccountId)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [activeTab, selectedAccountId])

  const clearError = useCallback(() => setError(null), [])

  return {
    roster,
    accounts,
    selectedAccountId,
    loadingRoster,
    loadingAccounts,
    error,
    activeTab,
    authStatus,
    groupedRoster,
    showAddForm,
    editEntry,
    deleteTarget,
    upgradeTarget,
    ascendTarget,
    upgradeRefreshKey,
    setSelectedAccountId,
    setActiveTab,
    setDeleteTarget,
    setUpgradeTarget,
    setAscendTarget,
    setShowAddForm,
    startEditEntry,
    confirmDelete,
    confirmUpgrade,
    confirmAscend,
    handleFormSuccess,
    handleSetAttackPreference,
    clearError,
    filters,
    setFilterPatch,
    resetFilters,
    availableClasses,
    filteredCount: filteredRoster.length,
    totalCount: roster.length,
    hasActiveFilters: isFilterActive(filters),
    masteries,
    masteryForm,
    loadingMasteries,
    savingMasteries,
    updateMasteryField,
    handleSaveMasteries,
  }
}
