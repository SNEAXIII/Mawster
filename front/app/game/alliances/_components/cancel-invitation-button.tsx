'use client'

import { useState } from 'react'
import { X } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import type { AllianceInvitation } from '@/app/services/game'
import { Button } from '@/components/ui/button'
import { ConfirmationDialog } from '@/components/confirmation-dialog'

type CancelInvitationButtonProps = Readonly<{
  invitation: AllianceInvitation
  index: number
  onConfirm: () => void
}>

export function CancelInvitationButton({
  invitation,
  index,
  onConfirm,
}: CancelInvitationButtonProps) {
  const { t } = useI18n()
  const a = t.game.alliances
  const [open, setOpen] = useState(false)
  const fill = (text: string) => text.replace('{pseudo}', invitation.game_account_pseudo)
  const role = invitation.type === 'visitor' ? a.visitorBadge : a.memberBadge

  return (
    <>
      <Button
        size='sm'
        variant='ghost'
        className='text-destructive hover:text-destructive/80 hover:bg-destructive/10'
        onClick={() => setOpen(true)}
        data-cy={`cancel-invitation-${index}`}
      >
        <X className='size-3 mr-1' />
        {a.cancelInvitation}
      </Button>
      <ConfirmationDialog
        open={open}
        onOpenChange={setOpen}
        title={fill(a.cancelInvitationConfirmTitle)}
        description={fill(a.cancelInvitationConfirmDesc).replace('{role}', role.toLowerCase())}
        onConfirm={onConfirm}
        confirmText={a.cancelInvitationConfirm}
        variant='destructive'
        dataCy='cancel-invitation-dialog'
      >
        <p className='text-sm text-muted-foreground'>
          {a.cancelInvitationConfirmInvitedBy.replace('{pseudo}', invitation.invited_by_pseudo)}
        </p>
      </ConfirmationDialog>
    </>
  )
}
