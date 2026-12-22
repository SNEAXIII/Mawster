'use client'

import { useState } from 'react'
import { Shapes } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import DiversityDialog from './diversity-dialog'

interface DiversityButtonProps {
  allianceId: string
  bg: number
}

export default function DiversityButton({ allianceId, bg }: Readonly<DiversityButtonProps>) {
  const { t } = useI18n()
  const [open, setOpen] = useState(false)

  return (
    <>
      <Button
        variant='outline'
        size='sm'
        data-cy='defense-diversity-btn'
        onClick={() => setOpen(true)}
        disabled={!allianceId}
        title={t.game.defense.diversity.button}
      >
        <Shapes className='w-4 h-4 mr-1' />
        {t.game.defense.diversity.button}
      </Button>
      <DiversityDialog
        open={open}
        onOpenChange={setOpen}
        allianceId={allianceId}
        bg={bg}
      />
    </>
  )
}
