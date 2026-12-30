'use client'

import { FiTrash2 } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'

interface RosterDeleteActionProps {
  usedInWar: boolean
  onDelete: () => void
}

export default function RosterDeleteAction({
  usedInWar,
  onDelete,
}: Readonly<RosterDeleteActionProps>) {
  const { t } = useI18n()

  return (
    <>
      <Button
        variant='outline'
        size='sm'
        onClick={onDelete}
        disabled={usedInWar}
        data-cy='champion-delete'
      >
        <FiTrash2 />
        {t.common.delete}
      </Button>
      {usedInWar && (
        <p
          className='basis-full text-xs text-muted-foreground'
          data-cy='champion-delete-blocked'
        >
          {t.roster.errors.deleteUsedInWar}
        </p>
      )}
    </>
  )
}
