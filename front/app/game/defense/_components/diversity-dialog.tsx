'use client'

import { useState } from 'react'
import { Loader2 } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { ToggleButton, ToggleGroup } from '@/components/toggle-button'
import { useDiversity } from '../_hooks/use-diversity'
import DiversityAllianceGrid from './diversity-alliance-grid'
import DiversityGroupGrid from './diversity-group-grid'

type DiversityMode = 'alliance' | 'group'

interface DiversityDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  allianceId: string
  bg: number
}

export default function DiversityDialog({
  open,
  onOpenChange,
  allianceId,
  bg,
}: Readonly<DiversityDialogProps>) {
  const { t } = useI18n()
  const [mode, setMode] = useState<DiversityMode>('alliance')
  const { loading, plans } = useDiversity(allianceId, open)
  const grid =
    mode === 'alliance' ? (
      <DiversityAllianceGrid plans={plans} />
    ) : (
      <DiversityGroupGrid active={plans[bg]} />
    )

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
    >
      <DialogContent
        className='max-w-2xl'
        data-cy='diversity-dialog'
      >
        <DialogHeader>
          <DialogTitle>{t.game.defense.diversity.title}</DialogTitle>
          {mode === 'group' && (
            <DialogDescription>
              {t.game.defense.diversity.groupSubtitle.replace('{bg}', String(bg))}
            </DialogDescription>
          )}
        </DialogHeader>
        <div className='flex'>
          <ToggleGroup>
            <ToggleButton
              active={mode === 'alliance'}
              onClick={() => setMode('alliance')}
              dataCy='diversity-mode-alliance'
            >
              {t.game.defense.diversity.modeAlliance}
            </ToggleButton>
            <ToggleButton
              active={mode === 'group'}
              onClick={() => setMode('group')}
              dataCy='diversity-mode-group'
            >
              {t.game.defense.diversity.modeGroup}
            </ToggleButton>
          </ToggleGroup>
        </div>
        <div className='max-h-[60vh] overflow-y-auto'>
          {loading ? (
            <div className='flex justify-center py-8'>
              <Loader2 className='size-6 animate-spin text-muted-foreground' />
            </div>
          ) : (
            grid
          )}
        </div>
      </DialogContent>
    </Dialog>
  )
}
