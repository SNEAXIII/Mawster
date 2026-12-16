'use client'

import { useI18n } from '@/app/i18n'
import { ConfirmationDialog } from '@/components/confirmation-dialog'
import { AllianceMemberAction } from '../_viewmodels/use-alliance-actions'

export type RoleAction =
  | typeof AllianceMemberAction.PROMOTE
  | typeof AllianceMemberAction.DEMOTE
  | typeof AllianceMemberAction.PROMOTE_STRATEGIST
  | typeof AllianceMemberAction.DEMOTE_STRATEGIST

type MemberRoleDialogProps = Readonly<{
  action: RoleAction | null
  pseudo: string
  isStrategist: boolean
  onOpenChange: (open: boolean) => void
  onConfirm: (action: RoleAction) => void
}>

/** One dialog for every rank change, listing the rights the member gains or loses. */
export function MemberRoleDialog({
  action,
  pseudo,
  isStrategist,
  onOpenChange,
  onConfirm,
}: MemberRoleDialogProps) {
  const { t } = useI18n()
  const a = t.game.alliances
  const r = a.roleConfirm

  const copy: Record<RoleAction, { title: string; confirm: string; effects: string[] }> = {
    [AllianceMemberAction.PROMOTE]: {
      title: r.promoteTitle,
      confirm: a.promoteOfficer,
      effects: [r.promoteGrant, ...(isStrategist ? [r.promoteReplacesStrategist] : [])],
    },
    [AllianceMemberAction.DEMOTE]: {
      title: r.demoteTitle,
      confirm: a.demoteOfficer,
      effects: [r.demoteRevoke, r.demoteFallback],
    },
    [AllianceMemberAction.PROMOTE_STRATEGIST]: {
      title: r.promoteStrategistTitle,
      confirm: a.promoteStrategist,
      effects: [r.promoteStrategistGrant, r.promoteStrategistLimit],
    },
    [AllianceMemberAction.DEMOTE_STRATEGIST]: {
      title: r.demoteStrategistTitle,
      confirm: a.demoteStrategist,
      effects: [r.demoteStrategistRevoke],
    },
  }
  const current = action ? copy[action] : null
  const fill = (text: string) => text.replaceAll('{pseudo}', pseudo)

  return (
    <ConfirmationDialog
      open={action !== null}
      onOpenChange={onOpenChange}
      title={current ? fill(current.title) : ''}
      description={fill(r.desc)}
      onConfirm={() => action && onConfirm(action)}
      confirmText={current?.confirm}
      dataCy='member-role-dialog'
    >
      <ul className='list-disc space-y-1 pl-5 text-left text-sm text-muted-foreground'>
        {current?.effects.map((effect) => (
          <li key={effect}>{fill(effect)}</li>
        ))}
      </ul>
    </ConfirmationDialog>
  )
}
