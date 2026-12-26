'use client'

import { useRef, useState } from 'react'
import { useI18n } from '@/app/i18n'
import { useRequiredSession } from '@/hooks/use-required-session'
import { FullPageSpinner } from '@/components/full-page-spinner'
import { LayoutTemplate, Map as MapIcon, Shield } from 'lucide-react'
import { ToggleButton, ToggleGroup } from '@/components/toggle-button'
import { DefenseActionsProvider } from '@/app/contexts/defense-actions-context'
import { ExportModeProvider } from '@/app/contexts/export-mode-context'
import { useImageExport } from '@/hooks/use-image-export'
import DefenseHeader from './defense-header'
import PlanWorkspace from './plan-workspace'
import TemplateWorkspace from './template-workspace'
import { useDefenseViewModel } from '../_viewmodels/use-defense-viewmodel'

type DefenseTab = 'plans' | 'templates'

interface DefensePageContentProps {
  onStateChange?: (allianceId: string, bg: number) => void
  initialAllianceId?: string
  initialBg?: number
}

export default function DefensePageContent({
  onStateChange,
  initialAllianceId,
  initialBg,
}: Readonly<DefensePageContentProps> = {}) {
  const { t } = useI18n()
  const { status } = useRequiredSession()

  const vm = useDefenseViewModel({ onStateChange, initialAllianceId, initialBg })
  const [tab, setTab] = useState<DefenseTab>('plans')

  const exportDefenseMapRef = useRef<HTMLDivElement>(null)
  const exportDefenseAssignementsRef = useRef<HTMLDivElement>(null)
  const { exporting, exportImage } = useImageExport()

  const selectedAlliance = vm.alliances.find((a) => a.id === vm.selectedAllianceId) ?? null

  const exportDefense = (target: 'map' | 'assignments') => {
    const ref = target === 'map' ? exportDefenseMapRef : exportDefenseAssignementsRef
    const allianceName = selectedAlliance?.name ?? 'alliance'
    const date = new Date().toISOString().split('T')[0]
    return exportImage(ref, `defense-${target}-bg${vm.selectedBg}-${allianceName}-${date}.jpg`)
  }

  if (vm.loading || status === 'loading') return <FullPageSpinner />

  if (vm.alliances.length === 0) {
    return (
      <div className='flex flex-col items-center justify-center py-20 text-center'>
        <Shield className='size-16 text-muted-foreground mb-4' />
        <p className='text-muted-foreground'>{t.game.defense.noAlliance}</p>
      </div>
    )
  }

  return (
    <div className='flex flex-col gap-4'>
      <ExportModeProvider value={exporting}>
        <DefenseActionsProvider value={vm.gridActions}>
          <DefenseHeader
            alliances={vm.alliances}
            selectedAllianceId={vm.selectedAllianceId}
            onAllianceChange={vm.handleAllianceChange}
            selectedBg={vm.selectedBg}
            onBgChange={vm.handleBgChange}
            canManage={vm.userCanPlace}
            format={vm.format}
            onFormatChange={vm.setFormat}
            onExportMapClick={() => exportDefense('map')}
            onExportListClick={() => exportDefense('assignments')}
            exporting={exporting}
            showBg={!vm.userCanPlace || tab === 'plans'}
          >
            {vm.userCanPlace && (
              <ToggleGroup dataCy='defense-tab-toggle'>
                <ToggleButton
                  active={tab === 'plans'}
                  onClick={() => setTab('plans')}
                  dataCy='defense-tab-plans'
                >
                  <MapIcon className='size-3.5' />
                  {t.game.defense.tabs.plans}
                </ToggleButton>
                <ToggleButton
                  active={tab === 'templates'}
                  onClick={() => setTab('templates')}
                  dataCy='defense-tab-templates'
                >
                  <LayoutTemplate className='size-3.5' />
                  {t.game.defense.tabs.templates}
                </ToggleButton>
              </ToggleGroup>
            )}
          </DefenseHeader>
          {(!vm.userCanPlace || tab === 'plans') && (
            <PlanWorkspace
              vm={vm}
              exportDefenseMapRef={exportDefenseMapRef}
              exportDefenseAssignementsRef={exportDefenseAssignementsRef}
              exporting={exporting}
              selectedAlliance={selectedAlliance}
            />
          )}
          {vm.userCanPlace && tab === 'templates' && (
            <TemplateWorkspace
              allianceId={vm.selectedAllianceId}
              format={vm.format}
              bg={vm.selectedBg}
            />
          )}
        </DefenseActionsProvider>
      </ExportModeProvider>
    </div>
  )
}
