'use client'

import { useState } from 'react'
import { useI18n } from '@/app/i18n'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'
import { TextConfirmationDialog } from '@/components/text-confirmation-dialog'

interface ExcludeMemberDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  pseudo: string
  onConfirm: (clearDefense: boolean) => void
}

export function ExcludeMemberDialog({
  open,
  onOpenChange,
  pseudo,
  onConfirm,
}: Readonly<ExcludeMemberDialogProps>) {
  const { t } = useI18n()
  const [clearDefense, setClearDefense] = useState(false)
  const [wasOpen, setWasOpen] = useState(open)

  // Reset during render so every opening starts unchecked, whoever closed it last.
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setClearDefense(false)
  }

  return (
    <TextConfirmationDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.common.confirm}
      description={t.game.alliances.excludeConfirm.replace('{pseudo}', pseudo)}
      onConfirm={() => onConfirm(clearDefense)}
      confirmationWord={t.game.alliances.excludeTypeConfirmPlaceholder}
      inputLabel={t.game.alliances.excludeTypeConfirm}
      confirmText={t.game.alliances.excludeMember}
      variant='destructive'
    >
      <div className='mt-3 flex items-start gap-2'>
        <Checkbox
          id='clear-defense-checkbox'
          checked={clearDefense}
          onCheckedChange={(v) => setClearDefense(v === true)}
          data-cy='clear-defense-checkbox'
        />
        <Label
          htmlFor='clear-defense-checkbox'
          className='cursor-pointer text-sm font-normal leading-tight text-muted-foreground'
        >
          {t.game.alliances.clearDefenseLabel}
        </Label>
      </div>
    </TextConfirmationDialog>
  )
}
