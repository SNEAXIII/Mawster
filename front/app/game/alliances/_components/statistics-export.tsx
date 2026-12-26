'use client'

import type { ReactNode, RefObject } from 'react'
import { Camera } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { ExportModeProvider } from '@/app/contexts/export-mode-context'
import ExportHeader from '@/app/game/_components/export-header'
import { Button } from '@/components/ui/button'
import { cn } from '@/app/lib/utils'

interface StatisticsExportButtonProps {
  onClick: () => void
  disabled: boolean
  exporting: boolean
}

export function StatisticsExportButton({
  onClick,
  disabled,
  exporting,
}: Readonly<StatisticsExportButtonProps>) {
  const { t } = useI18n()
  const label = t.game.alliances.statistics.exportImage
  return (
    <Button
      variant='outline'
      size='sm'
      className='ml-auto'
      data-cy='statistics-export-image-btn'
      onClick={onClick}
      disabled={disabled}
      title={label}
    >
      <Camera className='w-4 h-4 mr-1' />
      {exporting ? '…' : label}
    </Button>
  )
}

interface StatisticsExportFrameProps {
  exporting: boolean
  exportRef: RefObject<HTMLDivElement | null>
  allianceTag: string
  allianceName: string
  modeLabel: string
  opponentName?: string
  bg?: number
  children: ReactNode
}

export function StatisticsExportFrame({
  exporting,
  exportRef,
  allianceTag,
  allianceName,
  modeLabel,
  opponentName,
  bg,
  children,
}: Readonly<StatisticsExportFrameProps>) {
  return (
    <ExportModeProvider value={exporting}>
      <div
        ref={exportRef}
        className={cn(exporting && 'dark bg-black p-2 w-max max-w-none overflow-visible')}
      >
        {exporting && (
          <ExportHeader
            allianceTag={allianceTag}
            allianceName={allianceName}
            modeLabel={modeLabel}
            opponentName={opponentName}
            bg={bg}
          />
        )}
        {children}
      </div>
    </ExportModeProvider>
  )
}

export function statisticsExportFilename(
  allianceName: string,
  seasonNumber: number | null
): string {
  const season = seasonNumber === null ? '' : `-s${seasonNumber}`
  return `statistics-${allianceName}${season}-${new Date().toISOString().split('T')[0]}.jpg`
}
