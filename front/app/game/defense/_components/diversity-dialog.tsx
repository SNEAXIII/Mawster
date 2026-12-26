'use client'

import { useState } from 'react'
import { Loader2 } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { ToggleButton, ToggleGroup } from '@/components/toggle-button'
import { DIVERSITY_BATTLEGROUPS, filterCatalog, useDiversity } from '../_hooks/use-diversity'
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
  const [search, setSearch] = useState('')
  const [groupBg, setGroupBg] = useState(bg)
  const [wasOpen, setWasOpen] = useState(open)
  const { loading, plans, catalog } = useDiversity(allianceId, open)

  // Each opening starts Group mode on the header's Battlegroup, without touching the page's.
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setGroupBg(bg)
  }

  const champions = filterCatalog(catalog, search)
  const grid =
    mode === 'alliance' ? (
      <DiversityAllianceGrid
        catalog={champions}
        plans={plans}
      />
    ) : (
      <DiversityGroupGrid
        catalog={champions}
        active={plans[groupBg]}
      />
    )

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
    >
      <DialogContent
        className='max-w-4xl p-4 sm:p-6'
        data-cy='diversity-dialog'
      >
        <DialogHeader>
          <DialogTitle>{t.game.defense.diversity.title}</DialogTitle>
        </DialogHeader>
        <div className='flex flex-wrap items-center gap-2'>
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
          {mode === 'group' && (
            <ToggleGroup>
              {DIVERSITY_BATTLEGROUPS.map((n) => (
                <ToggleButton
                  key={n}
                  active={groupBg === n}
                  onClick={() => setGroupBg(n)}
                  dataCy={`diversity-bg-${n}`}
                >
                  G{n}
                </ToggleButton>
              ))}
            </ToggleGroup>
          )}
        </div>
        <Input
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t.game.defense.diversity.search}
          data-cy='diversity-search'
        />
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
