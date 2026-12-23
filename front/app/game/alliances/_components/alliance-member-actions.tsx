'use client'

import { useState } from 'react'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ConfirmationDialog } from '@/components/confirmation-dialog'
import { MemberRoleDialog, type RoleAction } from './member-role-dialog'
import { TextConfirmationDialog } from '@/components/text-confirmation-dialog'
import {
  Crown,
  MapPlus,
  MapMinus,
  MoreHorizontal,
  ShieldCheck,
  ShieldMinus,
  UserMinus,
} from 'lucide-react'
import type { Alliance } from '@/app/services/game'
import { useAllianceRole } from '@/hooks/use-alliance-role'
import { AllianceMemberAction, type AllianceActions } from '../_viewmodels/use-alliance-actions'

interface AllianceMember {
  id: string
  game_pseudo: string
  is_owner: boolean
  is_officer: boolean
  is_strategist: boolean
}

interface AllianceMemberActionsProps {
  member: AllianceMember
  alliance: Alliance
  actions: AllianceActions
}

export function AllianceMemberActions({
  member,
  alliance,
  actions,
}: Readonly<AllianceMemberActionsProps>) {
  const { t } = useI18n()
  const { isMine: isMineCheck, isOwner, canManage } = useAllianceRole()

  const memberIsMine = isMineCheck(member.id)
  const userIsOwner = isOwner(alliance)
  const userCanManage = canManage(alliance)
  const allianceId = alliance.id

  const [isLoading, setIsLoading] = useState<Record<AllianceMemberAction, boolean>>({
    promote: false,
    demote: false,
    promote_strategist: false,
    demote_strategist: false,
    remove: false,
    leave: false,
    transfer_owner: false,
  })
  const [pendingRole, setPendingRole] = useState<RoleAction | null>(null)
  const [isExcludeDialogOpen, setIsExcludeDialogOpen] = useState(false)
  const [isLeaveDialogOpen, setIsLeaveDialogOpen] = useState(false)
  const [isTransferDialogOpen, setIsTransferDialogOpen] = useState(false)

  const closeDialog: Partial<Record<AllianceMemberAction, () => void>> = {
    [AllianceMemberAction.PROMOTE]: () => setPendingRole(null),
    [AllianceMemberAction.DEMOTE]: () => setPendingRole(null),
    [AllianceMemberAction.PROMOTE_STRATEGIST]: () => setPendingRole(null),
    [AllianceMemberAction.DEMOTE_STRATEGIST]: () => setPendingRole(null),
    [AllianceMemberAction.REMOVE]: () => setIsExcludeDialogOpen(false),
    [AllianceMemberAction.LEAVE]: () => setIsLeaveDialogOpen(false),
    [AllianceMemberAction.TRANSFER_OWNER]: () => setIsTransferDialogOpen(false),
  }

  const handleAction = async (action: AllianceMemberAction) => {
    setIsLoading((prev) => ({ ...prev, [action]: true }))
    if (await actions.runMemberAction(allianceId, member, action)) closeDialog[action]?.()
    setIsLoading((prev) => ({ ...prev, [action]: false }))
  }

  const canPromote = userIsOwner && !member.is_owner && !member.is_officer
  const canDemote = userIsOwner && !member.is_owner && member.is_officer
  const canPromoteStrategist =
    userCanManage && !member.is_owner && !member.is_officer && !member.is_strategist
  const canDemoteStrategist = userCanManage && !member.is_owner && member.is_strategist
  const canLeave = !member.is_owner && memberIsMine
  const canExclude = !member.is_owner && !memberIsMine && userCanManage
  const canTransferOwner = userIsOwner && member.is_officer && !member.is_owner

  if (
    !canPromote &&
    !canDemote &&
    !canPromoteStrategist &&
    !canDemoteStrategist &&
    !canLeave &&
    !canExclude &&
    !canTransferOwner
  )
    return null

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            variant='ghost'
            size='icon'
            className='shrink-0 text-muted-foreground hover:text-foreground hover:bg-accent'
            data-cy={`member-actions-${member.game_pseudo}`}
          >
            <MoreHorizontal className='size-3.5' />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align='end'>
          {canPromote && (
            <DropdownMenuItem
              onClick={() => setPendingRole(AllianceMemberAction.PROMOTE)}
              className='text-primary flex items-center'
              disabled={isLoading.promote}
              data-cy={`promote-officer-${member.game_pseudo}`}
            >
              <ShieldCheck className='mr-2 size-4' />
              {t.game.alliances.promoteOfficer}
            </DropdownMenuItem>
          )}
          {canPromoteStrategist && (
            <DropdownMenuItem
              onClick={() => setPendingRole(AllianceMemberAction.PROMOTE_STRATEGIST)}
              className='text-sky-500 flex items-center'
              disabled={isLoading.promote_strategist}
              data-cy={`promote-strategist-${member.game_pseudo}`}
            >
              <MapPlus className='mr-2 size-4' />
              {t.game.alliances.promoteStrategist}
            </DropdownMenuItem>
          )}
          {canDemoteStrategist && (
            <DropdownMenuItem
              onClick={() => setPendingRole(AllianceMemberAction.DEMOTE_STRATEGIST)}
              className='text-sky-500/70 flex items-center'
              disabled={isLoading.demote_strategist}
              data-cy={`demote-strategist-${member.game_pseudo}`}
            >
              <MapMinus className='mr-2 size-4' />
              {t.game.alliances.demoteStrategist}
            </DropdownMenuItem>
          )}
          {canTransferOwner && (
            <DropdownMenuItem
              onClick={() => setIsTransferDialogOpen(true)}
              className='text-yellow-500 flex items-center'
              disabled={isLoading.transfer_owner}
              data-cy={`transfer-owner-${member.game_pseudo}`}
            >
              <Crown className='mr-2 size-4' />
              {t.game.alliances.transferOwner}
            </DropdownMenuItem>
          )}
          {canDemote && (
            <DropdownMenuItem
              onClick={() => setPendingRole(AllianceMemberAction.DEMOTE)}
              className='text-amber-500 flex items-center'
              disabled={isLoading.demote}
              data-cy={`demote-officer-${member.game_pseudo}`}
            >
              <ShieldMinus className='mr-2 size-4' />
              {t.game.alliances.demoteOfficer}
            </DropdownMenuItem>
          )}
          {canLeave && (
            <DropdownMenuItem
              onClick={() => setIsLeaveDialogOpen(true)}
              className='flex items-center'
              disabled={isLoading.leave}
              data-cy={`leave-alliance-${member.game_pseudo}`}
            >
              <UserMinus className='mr-2 size-4' />
              {t.game.alliances.leaveAlliance}
            </DropdownMenuItem>
          )}
          {canExclude && (
            <DropdownMenuItem
              onClick={() => setIsExcludeDialogOpen(true)}
              className='text-destructive flex items-center'
              disabled={isLoading.remove}
              data-cy={`exclude-member-${member.game_pseudo}`}
            >
              <UserMinus className='mr-2 size-4' />
              {t.game.alliances.excludeMember}
            </DropdownMenuItem>
          )}
        </DropdownMenuContent>
      </DropdownMenu>

      <MemberRoleDialog
        action={pendingRole}
        pseudo={member.game_pseudo}
        isStrategist={member.is_strategist}
        onOpenChange={(open) => !open && setPendingRole(null)}
        onConfirm={(action) => void handleAction(action)}
      />

      <ConfirmationDialog
        open={isLeaveDialogOpen}
        onOpenChange={setIsLeaveDialogOpen}
        title={t.common.confirm}
        description={t.game.alliances.leaveConfirm.replace('{pseudo}', member.game_pseudo)}
        onConfirm={() => handleAction(AllianceMemberAction.LEAVE)}
        variant='destructive'
        confirmText={t.game.alliances.leaveAlliance}
      />

      <TextConfirmationDialog
        open={isExcludeDialogOpen}
        onOpenChange={setIsExcludeDialogOpen}
        title={t.common.confirm}
        description={t.game.alliances.excludeConfirm.replace('{pseudo}', member.game_pseudo)}
        onConfirm={() => handleAction(AllianceMemberAction.REMOVE)}
        confirmationWord={t.game.alliances.excludeTypeConfirmPlaceholder}
        inputLabel={t.game.alliances.excludeTypeConfirm}
        confirmText={t.game.alliances.excludeMember}
        variant='destructive'
      />

      <TextConfirmationDialog
        open={isTransferDialogOpen}
        onOpenChange={setIsTransferDialogOpen}
        title={t.game.alliances.transferOwner}
        description={t.game.alliances.transferOwnerConfirm
          .replace('{pseudo}', member.game_pseudo)
          .replace('{pseudo}', member.game_pseudo)}
        onConfirm={() => handleAction(AllianceMemberAction.TRANSFER_OWNER)}
        confirmationWord={member.game_pseudo}
        inputLabel={member.game_pseudo}
        confirmText={t.game.alliances.transferOwner}
      />
    </>
  )
}
