'use client'

import { useI18n } from '@/app/i18n'
import { CollapsibleSection } from '@/components/collapsible-section'
import { Button } from '@/components/ui/button'
import { SnapshotStatsTable } from './snapshot-stats-table'
import { useSnapshotStatsViewModel } from '../_viewmodels/use-snapshot-stats-viewmodel'

export default function KnowledgeBasePanel() {
  const { t } = useI18n()
  const { stats, active, outdated, loading, refreshResult, error, handleRefresh } =
    useSnapshotStatsViewModel()

  return (
    <div
      className='mt-6 flex flex-col gap-4'
      data-cy='knowledge-base-panel'
    >
      <div className='flex items-center gap-4'>
        <Button
          onClick={handleRefresh}
          disabled={loading}
          data-cy='refresh-wars-btn'
        >
          {loading ? t.admin.knowledgeBase.refreshing : t.admin.knowledgeBase.refreshButton}
        </Button>
        {refreshResult && <p className='text-sm text-muted-foreground'>{refreshResult}</p>}
      </div>

      {error && <p className='text-destructive text-sm'>{error}</p>}

      {stats.length === 0 ? (
        <p className='text-muted-foreground text-sm'>{t.admin.knowledgeBase.noData}</p>
      ) : (
        <>
          {active.length > 0 && (
            <SnapshotStatsTable
              rows={active}
              dataCy='snapshot-stats-table'
            />
          )}
          {outdated.length > 0 && (
            <div data-cy='outdated-alliances-section'>
              <CollapsibleSection
                title={t.admin.knowledgeBase.outdatedSection.replace(
                  '{{count}}',
                  String(outdated.length)
                )}
              >
                <SnapshotStatsTable
                  rows={outdated}
                  dataCy='outdated-stats-table'
                />
              </CollapsibleSection>
            </div>
          )}
        </>
      )}
    </div>
  )
}
