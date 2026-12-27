'use client'

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { useAllianceSelector } from '@/hooks/use-alliance-selector'
import { useI18n } from '@/app/i18n'
import { useVisiblePoll } from '@/hooks/use-visible-poll'
import { useAllianceRole } from '@/hooks/use-alliance-role'
import { toast } from 'sonner'
import { withToast } from '@/app/lib/with-toast'
import {
  type War,
  type WarPlacement,
  type WarBoosts,
  type WarDefenseSummary,
  type WarProgress,
  type AttackerChoice,
  type AvailableAttacker,
  type AvailablePrefightAttacker,
  type WarSynergy,
  type WarPrefight,
  type Provider,
  createWar,
  updateWar,
  endWar,
  getWarDefense,
  placeWarDefender,
  removeWarDefender,
  clearWarBg,
  clearWarBgAttackers,
  setWarBgReady,
  assignWarAttacker,
  removeWarAttacker,
  updateWarKo,
  updateWarAssistKo,
  updateWarBoosts,
  MAX_KO_COUNT,
  getWarSynergies,
  addWarSynergy,
  removeWarSynergy,
  getWarPrefights,
  addWarPrefight,
  removeWarPrefight,
  toggleCombatCompleted,
  toggleFightNotDone,
  togglePlanningError,
  assignWarAssist,
  removeWarAssist,
  getAvailableAttackers,
  getAvailablePrefightAttackers,
} from '@/app/services/war'
import { upsertWarFightNote, deleteWarFightNote } from '@/app/services/war-notes'
import { reportNote } from '@/app/services/moderation'
import { WarMode } from '@/app/game/war/_components/war-types'
import { useWarSelection } from './use-war-selection'

// ─── Types ────────────────────────────────────────────────────────────────────

type Alliance = ReturnType<typeof useAllianceSelector>['alliances'][number]

interface WarContextValue {
  // Alliance selection
  alliances: Alliance[]
  selectedAllianceId: string
  setSelectedAllianceId: (id: string) => void
  handleAllianceChange: (allianceId: string) => void
  selectedBg: number
  setSelectedBg: (bg: number) => void
  handleBgChange: (bg: number) => void
  loading: boolean
  canManageWar: boolean
  canPlaceWar: boolean
  isVisitor: boolean
  isMine: (gameAccountId: string) => boolean

  // War — `currentWar` is the War on screen, running or closed
  wars: War[]
  selectedWarId: string | null
  setSelectedWarId: (id: string) => void
  hasActiveWar: boolean
  isWarClosed: boolean
  isMapReadOnly: boolean
  currentWar: War | null
  activeWarId: string
  managementLoading: boolean
  warLoading: boolean
  placements: WarPlacement[]
  progress: WarProgress | null

  // Mode
  warMode: WarMode
  setWarMode: (mode: WarMode) => void

  // UI state
  selectorNode: number | null
  setSelectorNode: (node: number | null) => void
  attackerSelectorNode: number | null
  setAttackerSelectorNode: (node: number | null) => void
  showClearConfirm: boolean
  setShowClearConfirm: (show: boolean) => void
  showClearAttackersConfirm: boolean
  setShowClearAttackersConfirm: (show: boolean) => void
  showCreateDialog: boolean
  setShowCreateDialog: (show: boolean) => void
  showEndConfirm: boolean
  setShowEndConfirm: (show: boolean) => void
  pendingRemoveNode: number | null
  setPendingRemoveNode: (node: number | null) => void

  // Actions
  handleNodeClick: (node: number) => void
  handleCreateWar: (opponentName: string, bannedChampionIds: string[]) => Promise<void>
  handleEditWar: (opponentName: string, bannedChampionIds: string[]) => Promise<void>
  handleEndWar: (
    win: boolean,
    eloChange: number | null,
    opponentDeaths: number | null
  ) => Promise<void>
  refreshAlliances: () => Promise<void>
  /** Reloads the map without the loading spinner, as the poll does. */
  reloadWarSilently: () => void
  /** Runs a map write so a poll started before it cannot restore the old map. */
  write: <T>(call: () => Promise<T>) => Promise<T>
  handlePlaceDefender: (
    championId: string,
    championName: string,
    stars: number,
    rank: number,
    ascension: number
  ) => Promise<void>
  handleRemoveDefender: (node: number) => void
  handleConfirmRemoveDefender: () => Promise<void>
  handleClearBg: () => Promise<void>
  handleClearAttackers: () => Promise<void>
  isBgReady: boolean
  handleToggleBgReady: () => Promise<void>
  handleAssignAttacker: (attacker: AttackerChoice) => Promise<void>
  handleRemoveAttacker: (node: number) => Promise<void>
  handleAdjustKo: (node: number, delta: number) => void
  handleAdjustAssistKo: (node: number, delta: number) => void
  handleUpdateBoosts: (nodeNumber: number, boosts: WarBoosts) => Promise<void>
  loadAvailableAttackers: (
    gameAccountId?: string,
    nodeNumber?: number,
    includeDefense?: boolean,
    assistNodeNumber?: number
  ) => Promise<AvailableAttacker[]>
  loadAvailablePrefightAttackers: (nodeNumber?: number) => Promise<AvailablePrefightAttacker[]>

  // Synergy
  synergies: WarSynergy[]
  handleAddSynergy: (provider: Provider, targetChampionUserId: string) => Promise<void>
  handleRemoveSynergy: (synergyId: string) => Promise<void>

  // Prefight
  prefights: WarPrefight[]
  handleAddPrefight: (provider: Provider, targetNodeNumber: number) => Promise<void>
  handleRemovePrefight: (prefightId: string) => Promise<void>

  // Combat completion
  handleToggleCombatCompleted: (nodeNumber: number) => Promise<void>
  handleToggleFightNotDone: (nodeNumber: number) => Promise<void>
  handleTogglePlanningError: (nodeNumber: number) => Promise<void>

  // Assist
  handleAssignAssist: (nodeNumber: number, championUserId: string) => Promise<void>
  handleRemoveAssist: (nodeNumber: number) => Promise<void>

  // Fight note
  handleSaveNote: (nodeNumber: number, content: string) => Promise<void>
  handleDeleteNote: (nodeNumber: number) => Promise<void>
  handleReportNote: (noteId: string) => Promise<boolean>
}

// ─── Context ──────────────────────────────────────────────────────────────────

const WarContext = createContext<WarContextValue | null>(null)

export function useWar(): WarContextValue {
  const ctx = useContext(WarContext)
  if (!ctx) throw new Error('useWar must be used inside <WarProvider>')
  return ctx
}

// ─── Provider ─────────────────────────────────────────────────────────────────

const KO_FLUSH_DELAY_MS = 400
const koKey = (warId: string, nodeNumber: number, assist = false) =>
  `${warId}:${nodeNumber}${assist ? ':assist' : ''}`

export function WarProvider({
  children,
  onStateChange,
  initialAllianceId,
  initialBg,
  asPlainMember = false,
}: Readonly<{
  children: ReactNode
  onStateChange?: (allianceId: string, bg: number) => void
  initialAllianceId?: string
  initialBg?: number
  asPlainMember?: boolean
}>) {
  const { t } = useI18n()
  const { canManage, canPlace, isMine } = useAllianceRole()

  const {
    alliances,
    selectedAllianceId,
    setSelectedAllianceId,
    selectedBg,
    setSelectedBg,
    loading,
    refresh,
  } = useAllianceSelector({ initialAllianceId, initialBg })

  // ─── War state ─────────────────────────────────────────────────────────────
  const {
    wars,
    selectedWarId,
    setSelectedWarId,
    currentWar,
    hasActiveWar,
    loading: managementLoading,
    fetchWars,
    showWar,
  } = useWarSelection(selectedAllianceId)
  const [warMode, setWarMode] = useState<WarMode>(WarMode.Attackers)

  // ─── Dialog / selector state ───────────────────────────────────────────────
  const [showCreateDialog, setShowCreateDialog] = useState(false)
  const [showEndConfirm, setShowEndConfirm] = useState(false)

  // ─── Defense state ─────────────────────────────────────────────────────────
  const [warSummary, setWarSummary] = useState<WarDefenseSummary | null>(null)
  const [synergies, setSynergies] = useState<WarSynergy[]>([])
  const [prefights, setPrefights] = useState<WarPrefight[]>([])
  const [warLoading, setWarLoading] = useState(false)
  const [selectorNode, setSelectorNode] = useState<number | null>(null)
  const [attackerSelectorNode, setAttackerSelectorNode] = useState<number | null>(null)
  const [showClearConfirm, setShowClearConfirm] = useState(false)
  const [showClearAttackersConfirm, setShowClearAttackersConfirm] = useState(false)
  const [pendingRemoveNode, setPendingRemoveNode] = useState<number | null>(null)

  const tRef = useRef(t)
  useEffect(() => {
    tRef.current = t
  }, [t])

  // Bumped before and after every write: a fetch that overlapped one drops its snapshot.
  const writeSeq = useRef(0)
  const write = async <T,>(call: () => Promise<T>): Promise<T> => {
    writeSeq.current += 1
    try {
      return await call()
    } finally {
      writeSeq.current += 1
    }
  }

  // ─── Derived values ────────────────────────────────────────────────────────
  const activeWarId = currentWar?.id ?? ''
  // A response requested for a War that is no longer on screen is dropped.
  const shownWarId = useRef(activeWarId)
  useLayoutEffect(() => {
    shownWarId.current = activeWarId
  }, [activeWarId])
  const isShown = (warId: string) => shownWarId.current === warId
  const placements = useMemo<WarPlacement[]>(() => warSummary?.placements ?? [], [warSummary])

  // The battlegroup on screen is recounted from the placements we hold, so a KO
  // or a completed fight moves the counter right away instead of at the next
  // poll; the other two keep the server's numbers.
  const progress = useMemo<WarProgress | null>(() => {
    const served = warSummary?.progress
    if (!served) return null
    const live = placements.reduce(
      (acc, p) => ({
        completed: acc.completed + (p.fight_status !== 'pending' ? 1 : 0),
        ko_count: acc.ko_count + p.ko_count + p.assist_ko_count,
      }),
      { completed: 0, ko_count: 0 }
    )
    const battlegroups = served.battlegroups.map((bg) =>
      bg.battlegroup === warSummary.battlegroup ? { ...bg, ...live } : bg
    )
    return {
      total: served.total,
      completed: battlegroups.reduce((n, bg) => n + bg.completed, 0),
      ko_count: battlegroups.reduce((n, bg) => n + bg.ko_count, 0),
      battlegroups,
    }
  }, [warSummary, placements])
  const selectedAlliance = alliances.find((a) => a.id === selectedAllianceId)
  const canManageWar = !asPlainMember && selectedAlliance ? canManage(selectedAlliance) : false
  const canPlaceWar = !asPlainMember && selectedAlliance ? canPlace(selectedAlliance) : false
  const isVisitor = useMemo(
    () => alliances.find((a) => a.id === selectedAllianceId)?.isVisitor ?? false,
    [alliances, selectedAllianceId]
  )
  const isWarClosed = currentWar?.status === 'ended'
  const isMapReadOnly = isVisitor || (isWarClosed && !canPlaceWar)

  const handleAllianceChange = useCallback(
    (allianceId: string) => {
      setSelectedAllianceId(allianceId)
      onStateChange?.(allianceId, selectedBg)
    },
    [setSelectedAllianceId, onStateChange, selectedBg]
  )

  const handleBgChange = useCallback(
    (bg: number) => {
      setSelectedBg(bg)
      if (selectedAllianceId) onStateChange?.(selectedAllianceId, bg)
    },
    [setSelectedBg, onStateChange, selectedAllianceId]
  )

  // Auto-select first alliance when none is selected, or when the selected id
  // (e.g. from a shared link) is not among the user's alliances.
  useEffect(() => {
    if (alliances.length === 0) return
    const exists = alliances.some((a) => a.id === selectedAllianceId)
    if (!selectedAllianceId || !exists) {
      setSelectedAllianceId(alliances[0].id)
      onStateChange?.(alliances[0].id, selectedBg)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [alliances, selectedAllianceId, setSelectedAllianceId])

  // ─── Fetch war defense ─────────────────────────────────────────────────────
  const fetchWarDefense = useCallback(
    async (silent = false) => {
      const warId = activeWarId
      if (!selectedAllianceId || !warId) return
      if (!silent) setWarLoading(true)
      const seq = writeSeq.current
      try {
        const [summary, synergyList, prefightList] = await Promise.all([
          getWarDefense(selectedAllianceId, warId, selectedBg),
          getWarSynergies(selectedAllianceId, warId, selectedBg),
          getWarPrefights(selectedAllianceId, warId, selectedBg),
        ])
        if (seq !== writeSeq.current || shownWarId.current !== warId) return
        const pending = koPending.current
        setWarSummary({
          ...summary,
          placements: summary.placements.map((p) => {
            const koInFlight = pending[koKey(warId, p.node_number)]
            const assistInFlight = pending[koKey(warId, p.node_number, true)]
            return {
              ...p,
              ko_count: koInFlight?.value ?? p.ko_count,
              assist_ko_count: assistInFlight?.value ?? p.assist_ko_count,
            }
          }),
        })
        setSynergies(synergyList)
        setPrefights(prefightList)
      } catch {
        if (!silent) toast.error(tRef.current.game.war.loadError)
      } finally {
        if (!silent && shownWarId.current === warId) setWarLoading(false)
      }
    },
    [selectedAllianceId, activeWarId, selectedBg]
  )

  useEffect(() => {
    setSynergies([])
    setPrefights([])
  }, [activeWarId])

  useEffect(() => {
    setWarSummary(null)
    if (activeWarId) void fetchWarDefense()
  }, [activeWarId, selectedBg, fetchWarDefense])

  // Polling every 10s, on-screen tabs only
  useVisiblePoll(() => void fetchWarDefense(true), 10_000, Boolean(activeWarId) && !asPlainMember)

  const reloadSynergies = async () => {
    if (!selectedAllianceId || !activeWarId) return
    const seq = writeSeq.current
    const list = await getWarSynergies(selectedAllianceId, activeWarId, selectedBg)
    if (seq === writeSeq.current && isShown(activeWarId)) setSynergies(list)
  }

  const reloadPrefights = async () => {
    if (!selectedAllianceId || !activeWarId) return
    const seq = writeSeq.current
    const list = await getWarPrefights(selectedAllianceId, activeWarId, selectedBg)
    if (seq === writeSeq.current && isShown(activeWarId)) setPrefights(list)
  }

  // Handlers are rebuilt per render, so `activeWarId` here is the War the write targeted.
  const setPlacement = (updated: WarPlacement) => {
    if (!isShown(activeWarId)) return
    setWarSummary((prev) =>
      prev
        ? {
            ...prev,
            placements: prev.placements.some((p) => p.node_number === updated.node_number)
              ? prev.placements.map((p) => (p.node_number === updated.node_number ? updated : p))
              : [...prev.placements, updated],
          }
        : prev
    )
  }

  const loadAvailableAttackers = useCallback(
    (
      gameAccountId?: string,
      nodeNumber?: number,
      includeDefense?: boolean,
      assistNodeNumber?: number
    ) =>
      getAvailableAttackers(
        selectedAllianceId,
        activeWarId,
        selectedBg,
        gameAccountId,
        nodeNumber,
        includeDefense,
        assistNodeNumber
      ),
    [selectedAllianceId, activeWarId, selectedBg]
  )

  const loadAvailablePrefightAttackers = useCallback(
    (nodeNumber?: number) =>
      getAvailablePrefightAttackers(selectedAllianceId, activeWarId, selectedBg, nodeNumber),
    [selectedAllianceId, activeWarId, selectedBg]
  )

  // ─── Actions ───────────────────────────────────────────────────────────────

  const handleNodeClick = useCallback(
    (nodeNumber: number) => {
      if (!activeWarId) return
      const placement = placements.find((p) => p.node_number === nodeNumber)
      switch (warMode) {
        case WarMode.Attackers: {
          if (!placement) {
            toast.warning(t.game.war.defenderRequired)
            return
          }
          // Read-only viewers still open it for the node's detail; the selector hides assignment.
          setAttackerSelectorNode(nodeNumber)
          break
        }
        case WarMode.Defenders:
          if (!selectedAlliance || !canPlace(selectedAlliance)) return
          if (placement?.is_attacker_locked) {
            toast.info(t.game.war.attackerLocked)
            return
          }
          setSelectorNode(nodeNumber)
          break
        case WarMode.Export:
          break
      }
    },
    [activeWarId, warMode, placements, t, selectedAlliance, canPlace]
  )

  const handleCreateWar = async (opponentName: string, bannedChampionIds: string[]) => {
    await withToast(() => createWar(selectedAllianceId, opponentName, bannedChampionIds), {
      success: t.game.war.createSuccess.replace('{name}', opponentName),
      error: t.game.war.createError,
      onSuccess: showWar,
      rethrow: true,
    })
  }

  const handleEditWar = async (opponentName: string, bannedChampionIds: string[]) => {
    if (!currentWar) return
    await withToast(
      async () =>
        showWar(
          await updateWar(selectedAllianceId, currentWar.id, opponentName, bannedChampionIds)
        ),
      { success: t.game.war.editWarSuccess, error: t.game.war.editWarError, rethrow: true }
    )
  }

  const handleEndWar = async (
    win: boolean,
    eloChange: number | null,
    opponentDeaths: number | null
  ) => {
    if (!currentWar) return
    await withToast(
      async () => {
        await endWar(selectedAllianceId, currentWar.id, win, eloChange, opponentDeaths)
        await Promise.all([refresh(), fetchWars(currentWar.id)])
      },
      { success: t.game.war.endWarSuccess, error: t.game.war.endWarError }
    )
  }

  const handlePlaceDefender = async (
    championId: string,
    championName: string,
    stars: number,
    rank: number,
    ascension: number
  ) => {
    if (!selectedAllianceId || !activeWarId || selectorNode === null) return
    const node = selectorNode
    const replaced = placements.some((p) => p.node_number === node)
    await withToast(
      () =>
        write(() =>
          placeWarDefender(selectedAllianceId, activeWarId, selectedBg, {
            node_number: node,
            champion_id: championId,
            stars,
            rank,
            ascension,
          })
        ),
      {
        success: t.game.war.placeSuccess
          .replace('{name}', championName)
          .replace('{node}', String(node)),
        error: t.game.war.placeError,
        onSuccess: async (placement) => {
          setPlacement(placement)
          if (replaced) await Promise.all([reloadSynergies(), reloadPrefights()])
        },
      }
    )
  }

  const doRemoveDefender = async (nodeNumber: number) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () => write(() => removeWarDefender(selectedAllianceId, activeWarId, selectedBg, nodeNumber)),
      {
        success: t.game.war.removeSuccess,
        error: t.game.war.removeError,
        onSuccess: () => fetchWarDefense(true),
      }
    )
  }

  const handleRemoveDefender = (nodeNumber: number) => {
    if (!selectedAllianceId || !activeWarId) return
    const placement = warSummary?.placements.find((p) => p.node_number === nodeNumber)
    if (placement?.attacker_champion_user_id) {
      setPendingRemoveNode(nodeNumber)
      return
    }
    void doRemoveDefender(nodeNumber)
  }

  const handleConfirmRemoveDefender = async () => {
    if (pendingRemoveNode === null) return
    const node = pendingRemoveNode
    setPendingRemoveNode(null)
    await doRemoveDefender(node)
  }

  const handleClearBg = async () => {
    if (!selectedAllianceId || !activeWarId) return
    try {
      await write(() => clearWarBg(selectedAllianceId, activeWarId, selectedBg))
      toast.success(t.game.war.clearSuccess)
      await fetchWarDefense(true)
    } catch {
      toast.error(t.game.war.loadError)
    }
  }

  const handleClearAttackers = async () => {
    if (!selectedAllianceId || !activeWarId) return
    try {
      await write(() => clearWarBgAttackers(selectedAllianceId, activeWarId, selectedBg))
      toast.success(t.game.war.clearAttackersSuccess)
      await fetchWarDefense(true)
    } catch {
      toast.error(t.game.war.loadError)
    }
  }

  const isBgReady = warSummary?.is_ready ?? false
  const handleToggleBgReady = async () => {
    if (!selectedAllianceId || !activeWarId) return
    const ready = !isBgReady
    try {
      await write(() => setWarBgReady(selectedAllianceId, activeWarId, selectedBg, ready))
      setWarSummary((prev) => (prev ? { ...prev, is_ready: ready } : prev))
    } catch {
      toast.error(t.game.war.attackStatusError)
    }
  }

  const handleAssignAttacker = async (attacker: AttackerChoice) => {
    if (!selectedAllianceId || !activeWarId || attackerSelectorNode === null) return
    const nodeNumber = attackerSelectorNode
    const previous = warSummary?.placements.find((p) => p.node_number === nodeNumber)
    const replaced =
      !!previous?.attacker_champion_user_id &&
      previous.attacker_champion_user_id !== attacker.champion_user_id
    await withToast(
      () =>
        write(() =>
          assignWarAttacker(
            selectedAllianceId,
            activeWarId,
            selectedBg,
            nodeNumber,
            attacker.champion_user_id
          )
        ),
      {
        success: t.game.war.assignSuccess
          .replace('{name}', attacker.champion_name)
          .replace('{node}', String(nodeNumber)),
        error: t.game.war.assignError,
        onSuccess: async (placement) => {
          setPlacement(placement)
          if (replaced) await reloadSynergies()
        },
      }
    )
  }

  const handleRemoveAttacker = async (nodeNumber: number) => {
    if (!selectedAllianceId || !activeWarId) return
    dropKoPending(nodeNumber, false)
    dropKoPending(nodeNumber, true)
    await withToast(
      () => write(() => removeWarAttacker(selectedAllianceId, activeWarId, selectedBg, nodeNumber)),
      {
        success: t.game.war.removeAttackerSuccess,
        error: t.game.war.removeAttackerError,
        onSuccess: async (updated) => {
          setPlacement(updated)
          await Promise.all([reloadSynergies(), reloadPrefights()])
        },
      }
    )
  }

  // Nodes whose KO write has not landed yet. The poll must not roll them back,
  // and the next click must count from here rather than from the screen.
  const koPending = useRef<Record<string, { value: number; timer: ReturnType<typeof setTimeout> }>>(
    {}
  )

  useEffect(() => {
    const pending = koPending.current
    return () => Object.values(pending).forEach(({ timer }) => clearTimeout(timer))
  }, [])

  const patchPlacement = (nodeNumber: number, patch: Partial<WarPlacement>) => {
    if (!isShown(activeWarId)) return
    setWarSummary((prev) =>
      prev
        ? {
            ...prev,
            placements: prev.placements.map((p) =>
              p.node_number === nodeNumber ? { ...p, ...patch } : p
            ),
          }
        : prev
    )
  }

  const dropKoPending = (nodeNumber: number, assist: boolean) => {
    const key = koKey(activeWarId, nodeNumber, assist)
    clearTimeout(koPending.current[key]?.timer)
    delete koPending.current[key]
  }

  // Attacker and Assistor KOs share the node's cap, so each side counts the other's pending value.
  const adjustKo = (nodeNumber: number, delta: number, assist: boolean) => {
    if (!selectedAllianceId || !activeWarId) return

    const pending = koPending.current
    const key = koKey(activeWarId, nodeNumber, assist)
    const otherKey = koKey(activeWarId, nodeNumber, !assist)
    const field = assist ? 'assist_ko_count' : 'ko_count'
    const otherField = assist ? 'ko_count' : 'assist_ko_count'
    const placement = placements.find((p) => p.node_number === nodeNumber)
    const base = pending[key]?.value ?? placement?.[field] ?? 0
    const other = pending[otherKey]?.value ?? placement?.[otherField] ?? 0
    const cap = (currentWar?.max_ko_count ?? MAX_KO_COUNT) - other
    const koCount = Math.max(Math.min(base + delta, cap), 0)
    if (delta > 0 ? koCount <= base : koCount >= base) return

    const update = assist ? updateWarAssistKo : updateWarKo
    patchPlacement(nodeNumber, { [field]: koCount })
    if (pending[key]) clearTimeout(pending[key].timer)
    pending[key] = {
      value: koCount,
      timer: setTimeout(() => {
        update(selectedAllianceId, activeWarId, selectedBg, nodeNumber, koCount)
          .then((updated) => {
            if (pending[key]?.value === koCount) delete pending[key]
            // The other side's KO comes only from its own PATCH or a poll, never from this response.
            const patch: Partial<WarPlacement> = {
              ...updated,
              [field]: pending[key]?.value ?? updated[field],
            }
            delete patch[otherField]
            patchPlacement(nodeNumber, patch)
          })
          .catch((err: unknown) => {
            if (pending[key]?.value === koCount) delete pending[key]
            toast.error((err as Error).message || t.game.war.loadError)
            void fetchWarDefense(true)
          })
      }, KO_FLUSH_DELAY_MS),
    }
  }

  const handleAdjustKo = (nodeNumber: number, delta: number) => adjustKo(nodeNumber, delta, false)
  const handleAdjustAssistKo = (nodeNumber: number, delta: number) =>
    adjustKo(nodeNumber, delta, true)

  // Per node, the boost writes queued so far and how many clicks were made.
  const boostChain = useRef<Record<string, Promise<unknown>>>({})
  const boostSeq = useRef<Record<string, number>>({})

  const handleUpdateBoosts = async (nodeNumber: number, boosts: WarBoosts) => {
    if (!selectedAllianceId || !activeWarId) return
    const key = koKey(activeWarId, nodeNumber)
    const seq = (boostSeq.current[key] ?? 0) + 1
    boostSeq.current[key] = seq
    const previous = placements.find((p) => p.node_number === nodeNumber)
    patchPlacement(nodeNumber, boosts)
    // Each PUT carries the whole set, so they go out one at a time, in click order.
    const request = (boostChain.current[key] ?? Promise.resolve())
      .catch(() => {})
      .then(() =>
        write(() =>
          updateWarBoosts(selectedAllianceId, activeWarId, selectedBg, nodeNumber, boosts)
        )
      )
    boostChain.current[key] = request
    try {
      const updated = await request
      // An earlier click's answer would undo the clicks made since.
      if (boostSeq.current[key] === seq) setPlacement(updated)
    } catch (err: unknown) {
      if (boostSeq.current[key] === seq && previous) patchPlacement(nodeNumber, previous)
      toast.error((err as Error).message || t.game.war.boosts.updateError)
    }
  }

  const handleAddSynergy = async (provider: Provider, targetChampionUserId: string) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () =>
        write(() =>
          addWarSynergy(selectedAllianceId, activeWarId, selectedBg, provider, targetChampionUserId)
        ),
      {
        success: (synergy) =>
          t.game.war.synergy.addSuccess.replace('{target}', synergy.target_champion_name),
        error: t.game.war.synergy.addError,
        onSuccess: (synergy) => {
          if (isShown(activeWarId))
            setSynergies((prev) => [...prev.filter((s) => s.id !== synergy.id), synergy])
        },
      }
    )
  }

  const handleRemoveSynergy = async (synergyId: string) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () => write(() => removeWarSynergy(selectedAllianceId, activeWarId, selectedBg, synergyId)),
      {
        success: t.game.war.synergy.removeSuccess,
        error: t.game.war.synergy.removeError,
        onSuccess: reloadSynergies,
      }
    )
  }

  const handleAddPrefight = async (provider: Provider, targetNodeNumber: number) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () =>
        write(() =>
          addWarPrefight(selectedAllianceId, activeWarId, selectedBg, provider, targetNodeNumber)
        ),
      {
        success: (prefight) =>
          t.game.war.prefight.addSuccess.replace('#{node}', String(prefight.target_node_number)),
        error: t.game.war.prefight.addError,
        onSuccess: (prefight) => {
          if (isShown(activeWarId)) setPrefights((prev) => [...prev, prefight])
        },
      }
    )
  }

  const handleRemovePrefight = async (prefightId: string) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () => write(() => removeWarPrefight(selectedAllianceId, activeWarId, selectedBg, prefightId)),
      {
        success: t.game.war.prefight.removeSuccess,
        error: t.game.war.prefight.removeError,
        onSuccess: reloadPrefights,
      }
    )
  }

  const applyPlacementWrite = async (
    call: () => Promise<WarPlacement>,
    errorMessage: string,
    successMessage?: string
  ) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(() => write(call), {
      success: successMessage,
      error: errorMessage,
      onSuccess: setPlacement,
    })
  }

  const handleToggleCombatCompleted = (nodeNumber: number) =>
    applyPlacementWrite(
      () => toggleCombatCompleted(selectedAllianceId, activeWarId, selectedBg, nodeNumber),
      t.game.war.markCombatError
    )

  const handleToggleFightNotDone = (nodeNumber: number) =>
    applyPlacementWrite(
      () => toggleFightNotDone(selectedAllianceId, activeWarId, selectedBg, nodeNumber),
      t.game.war.markCombatError
    )

  const handleTogglePlanningError = (nodeNumber: number) =>
    applyPlacementWrite(
      () => togglePlanningError(selectedAllianceId, activeWarId, selectedBg, nodeNumber),
      t.game.war.markCombatError
    )

  const handleAssignAssist = (nodeNumber: number, championUserId: string) => {
    dropKoPending(nodeNumber, true)
    return applyPlacementWrite(
      () =>
        assignWarAssist(selectedAllianceId, activeWarId, selectedBg, nodeNumber, championUserId),
      t.game.war.assist.addError,
      t.game.war.assist.addSuccess
    )
  }

  const handleRemoveAssist = (nodeNumber: number) => {
    dropKoPending(nodeNumber, true)
    return applyPlacementWrite(
      () => removeWarAssist(selectedAllianceId, activeWarId, selectedBg, nodeNumber),
      t.game.war.assist.removeError,
      t.game.war.assist.removeSuccess
    )
  }

  const handleSaveNote = async (nodeNumber: number, content: string) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () =>
        write(() =>
          upsertWarFightNote(selectedAllianceId, activeWarId, selectedBg, nodeNumber, content)
        ),
      {
        success: t.game.war.noteSaved,
        error: t.game.war.loadError,
        onSuccess: (note) => patchPlacement(nodeNumber, { note: note.content, note_id: note.id }),
      }
    )
  }

  const handleDeleteNote = async (nodeNumber: number) => {
    if (!selectedAllianceId || !activeWarId) return
    await withToast(
      () =>
        write(() => deleteWarFightNote(selectedAllianceId, activeWarId, selectedBg, nodeNumber)),
      {
        success: t.game.war.noteDeleted,
        error: t.game.war.noteDeleteError,
        onSuccess: () =>
          patchPlacement(nodeNumber, { note: null, note_id: null, note_blocked: false }),
      }
    )
  }

  // A report can push the note past the auto-block threshold, so the map is reloaded.
  const handleReportNote = async (noteId: string) => {
    const reported = await withToast(
      async () => {
        await write(() => reportNote(noteId))
        return true
      },
      {
        success: t.moderation.reportSuccess,
        error: t.moderation.reportError,
        onSuccess: () => fetchWarDefense(true),
      }
    )
    return reported ?? false
  }

  // ─── Context value ─────────────────────────────────────────────────────────

  const value = useMemo<WarContextValue>(
    () => ({
      alliances,
      selectedAllianceId,
      setSelectedAllianceId,
      handleAllianceChange,
      selectedBg,
      setSelectedBg,
      handleBgChange,
      loading,
      canManageWar,
      canPlaceWar,
      isVisitor,
      isMine,
      wars,
      selectedWarId,
      setSelectedWarId,
      hasActiveWar,
      isWarClosed,
      isMapReadOnly,
      currentWar,
      activeWarId,
      managementLoading,
      warLoading,
      placements,
      progress,
      warMode,
      setWarMode,
      selectorNode,
      setSelectorNode,
      attackerSelectorNode,
      setAttackerSelectorNode,
      showClearConfirm,
      setShowClearConfirm,
      showClearAttackersConfirm,
      setShowClearAttackersConfirm,
      showCreateDialog,
      setShowCreateDialog,
      showEndConfirm,
      setShowEndConfirm,
      pendingRemoveNode,
      setPendingRemoveNode,
      handleNodeClick,
      handleCreateWar,
      handleEditWar,
      handleEndWar,
      refreshAlliances: refresh,
      reloadWarSilently: () => void fetchWarDefense(true),
      write,
      handlePlaceDefender,
      handleRemoveDefender,
      handleConfirmRemoveDefender,
      handleClearBg,
      handleClearAttackers,
      isBgReady,
      handleToggleBgReady,
      handleAssignAttacker,
      handleRemoveAttacker,
      handleAdjustKo,
      handleAdjustAssistKo,
      handleUpdateBoosts,
      loadAvailableAttackers,
      loadAvailablePrefightAttackers,
      synergies,
      handleAddSynergy,
      handleRemoveSynergy,
      prefights,
      handleAddPrefight,
      handleRemovePrefight,
      handleToggleCombatCompleted,
      handleToggleFightNotDone,
      handleTogglePlanningError,
      handleAssignAssist,
      handleRemoveAssist,
      handleSaveNote,
      handleDeleteNote,
      handleReportNote,
    }),
    // oxlint-disable-next-line react/exhaustive-deps
    [
      alliances,
      selectedAllianceId,
      handleAllianceChange,
      selectedBg,
      handleBgChange,
      loading,
      canManageWar,
      canPlaceWar,
      isVisitor,
      wars,
      selectedWarId,
      hasActiveWar,
      isWarClosed,
      isMapReadOnly,
      currentWar,
      activeWarId,
      managementLoading,
      warLoading,
      placements,
      progress,
      isBgReady,
      warMode,
      selectorNode,
      attackerSelectorNode,
      showClearConfirm,
      showClearAttackersConfirm,
      showCreateDialog,
      showEndConfirm,
      pendingRemoveNode,
      handleNodeClick,
      synergies,
      prefights,
      fetchWarDefense,
    ]
  )

  return <WarContext.Provider value={value}>{children}</WarContext.Provider>
}
