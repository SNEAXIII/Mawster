'use client'

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useI18n } from '@/app/i18n'
import { useWar } from '@/app/contexts/war-context'
import { ChevronRight } from 'lucide-react'
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Separator } from '@/components/ui/separator'
import { SearchInput } from '@/components/search-input'
import ChampionPortrait from '@/components/champion-portrait'
import { cn } from '@/app/lib/utils'
import { shortenChampionName } from '@/app/services/roster'
import { matchesSearch } from '@/app/lib/search'
import { getClassColors } from '@/app/lib/champion-class'
import { rarityBadgeClass, rarityLabel } from '@/app/game/defense/_components/defense-utils'
import { slotKey, type AvailableAttacker, type WarPlacement } from '@/app/services/war'
import AttackerEntryRow from './attacker-entry-row'
import WarNoteEditor from './war-note-editor'
import SuggestedAttackers from './suggested-attackers'
import { formatRate } from './suggestion-display'
import { useSuggestedAttackers } from './use-suggested-attackers'
import SelectorFilterBar from '@/app/game/_components/selector-filter-bar'
import RankRangeFilter from '@/app/game/_components/rank-range-filter'
import { useRarityFilter } from '@/app/game/_components/use-rarity-filter'
import { compareAttackers } from './attacker-order'
import { useCurrentSeason } from '@/hooks/use-current-season'

interface WarAttackerSelectorProps {
  open: boolean
  onClose: () => void
  nodeNumber: number
  placements: WarPlacement[]
  onSelect: (attacker: AvailableAttacker) => void
}

interface GroupedAttackers {
  pseudo: string
  gameAccountId: string
  attackers: AvailableAttacker[]
  assignedCount: number
}

export default function WarAttackerSelector({
  open,
  onClose,
  nodeNumber,
  placements,
  onSelect,
}: Readonly<WarAttackerSelectorProps>) {
  const { t } = useI18n()
  const {
    canManageWar,
    isWarClosed,
    isMapReadOnly,
    loadAvailableAttackers,
    currentWar,
    synergies,
    prefights,
  } = useWar()
  const currentSeason = useCurrentSeason()
  const maxAttackers =
    currentWar?.max_attackers_per_member ?? currentSeason?.max_attackers_per_member ?? 3
  const searchRef = useRef<HTMLInputElement>(null)
  const [showNote, setShowNote] = useState(false)
  const [available, setAvailable] = useState<AvailableAttacker[]>([])
  const [playerFilter, setPlayerFilter] = useState('')
  const [championSearch, setChampionSearch] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState(false)
  const [laneBlocked, setLaneBlocked] = useState(false)
  const [classFilter, setClassFilter] = useState('')
  const [sagaFilter, setSagaFilter] = useState(false)
  const [preferredFilter, setPreferredFilter] = useState(false)
  const [hideDetested, setHideDetested] = useState(false)
  const {
    range: rankRange,
    setRange: setRankRange,
    matches: matchRarity,
  } = useRarityFilter('mawster:war-attacker-rarity-tiers')

  const fetchAvailable = useCallback(async () => {
    setLoading(true)
    setError(false)
    setLaneBlocked(false)
    try {
      const data = await loadAvailableAttackers(undefined, nodeNumber)
      setAvailable(data)
      // Empty for this node: anybody listed without node_number was dropped on lanes.
      if (data.length === 0) setLaneBlocked((await loadAvailableAttackers()).length > 0)
    } catch {
      setError(true)
    } finally {
      setLoading(false)
    }
  }, [loadAvailableAttackers, nodeNumber])

  const currentPlacement = placements.find((p) => p.node_number === nodeNumber)
  const existingNote = currentPlacement?.note
  // Read-only viewers and locked nodes get the node's detail without the attacker picker.
  const canAssign = !isMapReadOnly && !currentPlacement?.is_attacker_locked
  const suggestions = useSuggestedAttackers(
    open && canAssign,
    nodeNumber,
    currentPlacement?.champion_id
  )
  const canManageNote = canManageWar && !isWarClosed
  const hasNoteSection =
    canManageNote || !!currentPlacement?.note || !!currentPlacement?.note_blocked

  useEffect(() => {
    if (open) {
      if (canAssign) void fetchAvailable()
      setPlayerFilter('')
      setChampionSearch('')
      setClassFilter('')
      setSagaFilter(false)
      setPreferredFilter(false)
      setHideDetested(false)
      // Unfold the note when one already exists, fold it otherwise.
      setShowNote(!!existingNote)
    }
    // oxlint-disable-next-line react/exhaustive-deps
  }, [open, fetchAvailable])

  // A note saved just before reopening can land after the effect above ran, which
  // would leave the editor folded for good. Unfold as soon as the note shows up.
  useEffect(() => {
    if (open && existingNote) setShowNote(true)
  }, [open, existingNote])

  // Mirrors the backend limit: distinct champions across node, synergy and prefight attackers.
  const attackerIdsByAccount = new Map<string, Set<string>>()
  const countAttacker = (accountId: string | null, championUserId: string | null) => {
    if (!accountId || !championUserId) return
    const ids = attackerIdsByAccount.get(accountId) ?? new Set<string>()
    ids.add(championUserId)
    attackerIdsByAccount.set(accountId, ids)
  }
  for (const p of placements) countAttacker(p.attacker_game_account_id, p.attacker_champion_user_id)
  for (const s of synergies) countAttacker(s.game_account_id, slotKey(s))
  for (const pf of prefights) countAttacker(pf.game_account_id, slotKey(pf))

  const availableClasses = useMemo(
    () =>
      Array.from(new Set(available.map((a) => a.champion_class))).sort((a, b) =>
        a.localeCompare(b)
      ),
    [available]
  )

  const availablePlayers = useMemo(
    () =>
      Array.from(new Set(available.map((a) => a.game_pseudo))).sort((a, b) => a.localeCompare(b)),
    [available]
  )

  const canReset =
    playerFilter !== '' ||
    championSearch !== '' ||
    classFilter !== '' ||
    sagaFilter ||
    preferredFilter ||
    hideDetested

  const handleReset = () => {
    setPlayerFilter('')
    setChampionSearch('')
    setClassFilter('')
    setSagaFilter(false)
    setPreferredFilter(false)
    setHideDetested(false)
  }

  const filtered = available.filter((a) => {
    const matchPlayer = !playerFilter || a.game_pseudo === playerFilter
    const matchChampion = matchesSearch(championSearch, a.champion_name, a.champion_alias)
    const matchClass = !classFilter || a.champion_class === classFilter
    const matchSaga = !sagaFilter || a.is_saga_attacker
    const matchPreferred = !preferredFilter || a.attack_preference === 'preferred'
    const matchDetested = !hideDetested || a.attack_preference !== 'detested'
    const matchTier = matchRarity(a.rarity)
    return (
      matchPlayer &&
      matchChampion &&
      matchClass &&
      matchSaga &&
      matchPreferred &&
      matchDetested &&
      matchTier
    )
  })

  const handleSelect = (attacker: AvailableAttacker) => {
    onSelect(attacker)
    onClose()
  }

  // Group by member
  const groupMap = new Map<string, GroupedAttackers>()
  for (const a of filtered) {
    let group = groupMap.get(a.game_account_id)
    if (!group) {
      group = {
        pseudo: a.game_pseudo,
        gameAccountId: a.game_account_id,
        attackers: [],
        assignedCount: attackerIdsByAccount.get(a.game_account_id)?.size ?? 0,
      }
      groupMap.set(a.game_account_id, group)
    }
    group.attackers.push(a)
  }
  const groups = Array.from(groupMap.values())
  for (const group of groups) group.attackers.sort(compareAttackers)

  let content: React.ReactNode
  if (loading) {
    content = <div className='text-center text-muted-foreground py-8'>{t.common.loading}</div>
  } else if (error) {
    content = (
      <div className='text-center text-destructive py-8'>{t.game.war.availableAttackersError}</div>
    )
  } else if (groups.length === 0) {
    content = (
      <div className='text-center text-muted-foreground py-8'>
        {laneBlocked ? t.game.war.noCompatibleAttackers : t.game.war.noAvailableAttackers}
      </div>
    )
  } else {
    content = groups.map((group) => (
      <div key={group.gameAccountId}>
        <div
          className='text-xs font-semibold text-muted-foreground uppercase tracking-wide mb-2 px-1'
          data-cy={`war-attacker-group-${group.pseudo}`}
        >
          {group.pseudo}{' '}
          <span
            className='text-primary font-bold'
            data-cy={`war-attacker-group-count-${group.pseudo}`}
          >
            {t.game.war.memberAttackers
              .replace('{count}', String(group.assignedCount))
              .replace('{max}', String(maxAttackers))}
          </span>
        </div>
        <div className='grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-2'>
          {group.attackers.map((a) => {
            const classColors = getClassColors(a.champion_class)
            const rate = suggestions.rates.get(a.champion_id)
            return (
              <button
                key={a.champion_user_id}
                className={cn(
                  'flex flex-col items-center gap-1 p-2 rounded-lg border transition-all',
                  'hover:ring-2 hover:ring-primary/60'
                )}
                onClick={() => handleSelect(a)}
                data-cy={`attacker-card-${a.champion_name.replaceAll(/\s+/g, '-')}`}
              >
                <ChampionPortrait
                  imageUrl={a.image_url}
                  championClass={a.champion_class}
                  name={a.champion_name}
                  rarity={a.rarity}
                  size={48}
                  attackPreference={a.attack_preference}
                  ascension={a.ascension}
                  is_saga_attacker={a.is_saga_attacker}
                  is_saga_defender={a.is_saga_defender}
                  sagaMode='attacker'
                />
                <span className='text-[10px] text-center truncate w-full leading-tight'>
                  {shortenChampionName(a.champion_name)}
                </span>
                <span
                  className={cn('text-[9px] font-mono leading-none', rarityBadgeClass(a.rarity))}
                >
                  {rarityLabel(a.rarity, a.signature, a.ascension)}
                </span>
                <span className={cn('text-[9px] font-medium', classColors.label)}>
                  {a.champion_class}
                </span>
                {rate !== undefined && (
                  <span
                    className='text-[10px] font-bold leading-none text-primary'
                    data-cy={`attacker-rate-${a.champion_name.replaceAll(/\s+/g, '-')}`}
                  >
                    {formatRate(rate)}
                  </span>
                )}
              </button>
            )
          })}
        </div>
      </div>
    ))
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(v) => !v && onClose()}
    >
      <DialogContent
        className='max-w-2xl max-h-[90vh] overflow-hidden flex flex-col gap-0 p-0'
        data-cy='war-attacker-search'
        onOpenAutoFocus={(e) => {
          // Default focus the champion search instead of the note textarea
          e.preventDefault()
          searchRef.current?.focus()
        }}
      >
        <DialogHeader className='px-6 py-4'>
          <DialogTitle>
            {(canAssign ? t.game.war.selectAttacker : t.game.war.nodeDetail).replace(
              '{node}',
              String(nodeNumber)
            )}
          </DialogTitle>
        </DialogHeader>
        {currentPlacement ? (
          <>
            <Separator />
            <div className='px-3'>
              <AttackerEntryRow
                placement={currentPlacement}
                mode='full'
              />
            </div>
            {hasNoteSection && (
              <div
                className='px-3 pb-1'
                data-cy='war-attacker-selector-note'
              >
                <button
                  type='button'
                  onClick={() => setShowNote((v) => !v)}
                  className='flex w-full items-center gap-1.5 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground'
                  data-cy='war-attacker-selector-note-toggle'
                  aria-expanded={showNote}
                >
                  <ChevronRight
                    className={cn('h-3.5 w-3.5 transition-transform', showNote && 'rotate-90')}
                  />
                  {t.game.war.noteLabel}
                  {currentPlacement.note && !showNote && (
                    <span className='h-1.5 w-1.5 rounded-full bg-primary' />
                  )}
                </button>
                {showNote && (
                  <WarNoteEditor
                    nodeNumber={nodeNumber}
                    note={currentPlacement.note ?? null}
                    noteId={currentPlacement.note_id ?? null}
                    noteBlocked={currentPlacement.note_blocked ?? false}
                    canManage={canManageNote}
                  />
                )}
              </div>
            )}
          </>
        ) : null}
        {canAssign && (
          <>
            <Separator />
            <div className='px-4 py-3 flex flex-col gap-2'>
              <SearchInput
                ref={searchRef}
                value={championSearch}
                onChange={setChampionSearch}
                placeholder={t.game.war.searchChampion}
                data-cy='war-attacker-search-champion'
              />
              <SelectorFilterBar
                classes={availableClasses}
                classFilter={classFilter}
                onClassChange={setClassFilter}
                players={availablePlayers}
                playerFilter={playerFilter}
                onPlayerChange={setPlayerFilter}
                toggles={[
                  {
                    key: 'saga',
                    label: t.game.war.sagaAttackerFilter,
                    active: sagaFilter,
                    onToggle: setSagaFilter,
                  },
                  {
                    key: 'preferred',
                    label: t.game.war.preferredAttackerFilter,
                    active: preferredFilter,
                    onToggle: setPreferredFilter,
                  },
                  {
                    key: 'hideDetested',
                    label: t.game.war.hideDetestedFilter,
                    active: hideDetested,
                    onToggle: setHideDetested,
                  },
                ]}
                canReset={canReset}
                onReset={handleReset}
              />
              <RankRangeFilter
                range={rankRange}
                onChange={setRankRange}
                label={t.game.war.rankFilter}
                cyPrefix='war-attacker-rarity'
              />
            </div>
            <Separator />
            <div className='overflow-y-auto flex-1 min-h-0 p-3 flex flex-col gap-4'>
              {currentPlacement && (
                <SuggestedAttackers
                  suggestions={suggestions}
                  defender={currentPlacement}
                  available={available}
                  search={championSearch}
                  onSelect={handleSelect}
                />
              )}
              {content}
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
