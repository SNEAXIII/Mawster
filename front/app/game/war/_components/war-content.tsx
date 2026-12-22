'use client'

import dynamic from 'next/dynamic'
import { useRequiredSession } from '@/hooks/use-required-session'
import { FullPageSpinner } from '@/components/full-page-spinner'
import { ConfirmationDialog } from '@/components/confirmation-dialog'
import { PageContainer } from '@/components/page-container'
import { useI18n } from '@/app/i18n'
import { useState } from 'react'
import { WarProvider, useWar } from '@/app/contexts/war-context'
import WarHeader from './war-header'
import WarTab from './war-tab'
import WarManagementBar from './war-management-bar'
import WarFormDialog from './war-form-dialog'
import AttackerEntryRow from './attacker-entry-row'
import EndWarDialog from './end-war-dialog'

const WarDefenderSelector = dynamic(() => import('./war-defender-selector'), {
  loading: () => <FullPageSpinner />,
})

const WarAttackerSelector = dynamic(() => import('./war-attacker-selector'), {
  loading: () => <FullPageSpinner />,
})

export default function WarContent({
  onStateChange,
  initialAllianceId,
  initialBg,
}: Readonly<{
  onStateChange?: (allianceId: string, bg: number) => void
  initialAllianceId?: string
  initialBg?: number
}>) {
  return (
    <WarProvider
      onStateChange={onStateChange}
      initialAllianceId={initialAllianceId}
      initialBg={initialBg}
    >
      <WarLayout />
    </WarProvider>
  )
}

function WarLayout() {
  const { t } = useI18n()
  useRequiredSession()

  const [showEditDialog, setShowEditDialog] = useState(false)

  const {
    alliances,
    selectedAllianceId,
    handleAllianceChange,
    loading,
    canManageWar,
    wars,
    selectedWarId,
    setSelectedWarId,
    hasActiveWar,
    currentWar,
    activeWarId,
    managementLoading,
    placements,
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
    handleCreateWar,
    handleEditWar,
    handleEndWar,
    handlePlaceDefender,
    handleAssignAttacker,
    handleConfirmRemoveDefender,
    handleClearBg,
    handleClearAttackers,
  } = useWar()

  if (loading) return <FullPageSpinner />

  const pendingPlacement =
    pendingRemoveNode !== null
      ? placements.find((p) => p.node_number === pendingRemoveNode)
      : undefined
  const attackedNodes = placements.filter((p) => p.attacker_champion_user_id)
  const unfinishedCount = attackedNodes.filter((p) => p.fight_status !== 'completed').length
  const completedCount = attackedNodes.length - unfinishedCount

  return (
    <PageContainer
      stack
      className='w-full sm:gap-6'
    >
      {alliances.length === 0 ? (
        <p className='text-muted-foreground'>{t.game.war.noAlliance}</p>
      ) : (
        <>
          <WarHeader
            alliances={alliances}
            selectedAllianceId={selectedAllianceId}
            onAllianceChange={handleAllianceChange}
            wars={wars}
            selectedWarId={selectedWarId}
            onWarChange={setSelectedWarId}
          />

          {/* ── Management bar (officers/owners only, no active war) ──── */}
          {canManageWar && !hasActiveWar && (
            <WarManagementBar
              currentWar={currentWar}
              loading={managementLoading}
              onClickDeclare={() => setShowCreateDialog(true)}
            />
          )}

          {/* ── War map ──────────────────────────────────── */}
          {activeWarId ? (
            <WarTab onEditClick={() => setShowEditDialog(true)} />
          ) : (
            <p className='text-muted-foreground'>{t.game.war.noActiveWar}</p>
          )}
        </>
      )}

      {/* Declare war dialog */}
      <WarFormDialog
        open={showCreateDialog}
        onClose={() => setShowCreateDialog(false)}
        onConfirm={handleCreateWar}
      />

      {/* Edit war dialog */}
      <WarFormDialog
        mode='edit'
        open={showEditDialog}
        onClose={() => setShowEditDialog(false)}
        onConfirm={handleEditWar}
        initialOpponentName={currentWar?.opponent_name ?? ''}
        initialBannedIds={currentWar?.banned_champions.map((c) => c.id) ?? []}
      />

      {/* End war dialog */}
      <EndWarDialog
        open={showEndConfirm}
        onOpenChange={setShowEndConfirm}
        hasSeason={!!currentWar?.season_id}
        currentElo={alliances.find((a) => a.id === selectedAllianceId)?.elo ?? 0}
        onConfirm={async (win, eloChange, opponentDeaths) => {
          await handleEndWar(win, eloChange, opponentDeaths)
        }}
      />

      {/* Defender champion selector */}
      <WarDefenderSelector
        open={selectorNode !== null}
        onClose={() => setSelectorNode(null)}
        nodeNumber={selectorNode ?? 0}
        currentPlacement={placements.find((p) => p.node_number === selectorNode)}
        onSelect={handlePlaceDefender}
      />

      {/* Attacker selector */}
      <WarAttackerSelector
        open={attackerSelectorNode !== null}
        onClose={() => setAttackerSelectorNode(null)}
        nodeNumber={attackerSelectorNode ?? 0}
        placements={placements}
        onSelect={handleAssignAttacker}
      />

      {/* Remove defender with attacker confirm dialog */}
      <ConfirmationDialog
        open={pendingRemoveNode !== null}
        onOpenChange={(open) => {
          if (!open) setPendingRemoveNode(null)
        }}
        onConfirm={handleConfirmRemoveDefender}
        title={t.game.war.removeDefenderWithAttackerTitle}
        description={t.game.war.removeDefenderWithAttackerDesc}
        variant='destructive'
      >
        {pendingPlacement && (
          <div className='flex justify-center'>
            <AttackerEntryRow
              placement={pendingPlacement}
              mode='full'
              readonly
            />
          </div>
        )}
      </ConfirmationDialog>

      {/* Clear confirm dialog */}
      <ConfirmationDialog
        open={showClearConfirm}
        onOpenChange={setShowClearConfirm}
        onConfirm={async () => {
          setShowClearConfirm(false)
          await handleClearBg()
        }}
        title={t.game.war.clearConfirmTitle}
        description={t.game.war.clearConfirmDesc}
        variant='destructive'
      />

      {/* Clear unfinished attackers confirm dialog */}
      <ConfirmationDialog
        open={showClearAttackersConfirm}
        onOpenChange={setShowClearAttackersConfirm}
        onConfirm={async () => {
          setShowClearAttackersConfirm(false)
          await handleClearAttackers()
        }}
        title={t.game.war.clearAttackersConfirmTitle}
        description={t.game.war.clearAttackersConfirmDesc
          .replace('{count}', String(unfinishedCount))
          .replace('{completed}', String(completedCount))}
        variant='destructive'
        dataCy='clear-war-attackers-dialog'
      />
    </PageContainer>
  )
}
