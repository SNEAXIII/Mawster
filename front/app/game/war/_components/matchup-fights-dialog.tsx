'use client'

import { useI18n } from '@/app/i18n'
import KnowledgeBaseTable from '@/app/game/knowledge-base/_components/knowledge-base-table'
import { shortenChampionName } from '@/app/services/roster'
import type { SeasonFormat } from '@/app/services/season'
import PaginationControls from '@/components/dashboard/pagination/pagination-controls'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { useMatchupFights } from './use-matchup-fights'

interface MatchupChampion {
  champion_id: string
  champion_name: string
}

interface MatchupFightsProps {
  allianceId: string
  attacker: MatchupChampion
  defender: MatchupChampion
  seasonFormat: SeasonFormat
  /** Leave out when the suggestions cover all nodes, or the total differs from their fight count. */
  nodeNumber?: number
  /** The War being edited: its own fights are not counted. */
  warId?: string
}

interface MatchupFightsDialogProps extends MatchupFightsProps {
  open: boolean
  onClose: () => void
}

export default function MatchupFightsDialog({
  open,
  onClose,
  ...matchup
}: Readonly<MatchupFightsDialogProps>) {
  return (
    <Dialog
      open={open}
      onOpenChange={(v) => !v && onClose()}
    >
      <DialogContent
        className='flex max-h-[90vh] w-[96vw] max-w-6xl flex-col gap-0 overflow-hidden p-0'
        data-cy='matchup-fights-dialog'
      >
        <MatchupFights {...matchup} />
      </DialogContent>
    </Dialog>
  )
}

/** Mounted with the dialog content only, so each opening starts from the first page. */
function MatchupFights({
  allianceId,
  attacker,
  defender,
  seasonFormat,
  nodeNumber,
  warId,
}: Readonly<MatchupFightsProps>) {
  const { t } = useI18n()
  const labels = t.game.war.suggestions
  const fights = useMatchupFights({
    allianceId,
    attackerId: attacker.champion_id,
    defenderId: defender.champion_id,
    seasonFormat,
    nodeNumber,
    excludeWarId: warId,
  })
  const { data, setPage } = fights
  const scope =
    nodeNumber === undefined
      ? labels.fightsAllNodes
      : labels.fightsOnNode.replace('{node}', String(nodeNumber))

  return (
    <>
      <DialogHeader className='px-6 py-4 pr-12'>
        <DialogTitle>
          {labels.fightsTitle
            .replace('{attacker}', shortenChampionName(attacker.champion_name))
            .replace('{defender}', shortenChampionName(defender.champion_name))}
        </DialogTitle>
        <DialogDescription>
          {scope.replace('{count}', String(data?.total ?? '…'))}
        </DialogDescription>
      </DialogHeader>
      <div className='flex min-h-0 min-w-0 flex-col gap-4 overflow-y-auto px-4 pb-4 sm:px-6 sm:pb-6'>
        {fights.error && <p className='text-sm text-destructive'>{labels.fightsError}</p>}
        {!data && fights.loading && (
          <p className='py-8 text-center text-muted-foreground'>{t.common.loading}</p>
        )}
        {data && (
          <>
            <PaginationControls
              currentPage={fights.page}
              totalPage={data.pages}
              usersPerPage={fights.size}
              canReset={fights.canReset}
              onUserPerPageChange={fights.handleSizeChange}
              onFirstPage={() => setPage(1)}
              onPreviousPage={() => setPage((p) => Math.max(1, p - 1))}
              onNextPage={() => setPage((p) => Math.min(data.pages, p + 1))}
              onLastPage={() => setPage(data.pages)}
              onResetPagination={fights.handleReset}
            />
            {/* shrink-0: overflow-x-auto would otherwise let the flex column squash the table. */}
            <div className='min-w-0 shrink-0'>
              <KnowledgeBaseTable
                records={data.items}
                loading={fights.loading}
                sortBy={fights.sortBy}
                sortOrder={fights.sortOrder}
                onSort={fights.handleSort}
                onReportNote={fights.handleReportNote}
              />
            </div>
          </>
        )}
      </div>
    </>
  )
}
