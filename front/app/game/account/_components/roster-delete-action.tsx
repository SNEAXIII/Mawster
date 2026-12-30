'use client'

import { FiTrash2 } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import type { DeletionBlocker } from '@/app/services/roster'

interface RosterDeleteActionProps {
  blocker: DeletionBlocker | null
  onDelete: () => void
}

export default function RosterDeleteAction({
  blocker,
  onDelete,
}: Readonly<RosterDeleteActionProps>) {
  const { t } = useI18n()

  return (
    <>
      <Button
        variant='outline'
        size='sm'
        onClick={onDelete}
        disabled={blocker !== null}
        data-cy='champion-delete'
      >
        <FiTrash2 />
        {t.common.delete}
      </Button>
      {blocker && (
        <p
          className='basis-full text-xs text-muted-foreground'
          data-cy='champion-delete-blocked'
        >
          {t.roster.deletionBlocked[blocker]}
        </p>
      )}
    </>
  )
}
