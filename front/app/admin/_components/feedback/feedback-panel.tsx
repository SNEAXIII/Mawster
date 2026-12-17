'use client'

import { useI18n } from '@/app/i18n'
import { ErrorBanner } from '@/components/error-banner'
import PaginationControls from '@/components/dashboard/pagination/pagination-controls'
import { Table, TableBody, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useAdminFeedback } from '../../_viewmodels/use-admin-feedback'
import FeedbackFilters from './feedback-filters'
import FeedbackRow from './feedback-row'
import FeedbackAverages from './feedback-averages'

export default function FeedbackPanel({
  onStatusChange,
}: Readonly<{ onStatusChange: () => void }>) {
  const { t } = useI18n()
  const vm = useAdminFeedback(onStatusChange)
  const s = t.admin.feedback
  const totalPage = vm.data?.pages ?? 0

  return (
    <div className='flex flex-col gap-4'>
      <div>
        <h2 className='text-lg font-semibold'>{s.title}</h2>
        <p className='text-muted-foreground text-sm'>{s.subtitle}</p>
      </div>
      <ErrorBanner
        message={vm.error}
        reportable={false}
      />
      {vm.data && (
        <PaginationControls
          currentPage={vm.page}
          totalPage={totalPage}
          usersPerPage={vm.size}
          canReset={vm.hasFilters}
          onUserPerPageChange={vm.changeSize}
          onFirstPage={() => vm.setPage(1)}
          onPreviousPage={() => vm.setPage(vm.page - 1)}
          onNextPage={() => vm.setPage(vm.page + 1)}
          onLastPage={() => vm.setPage(totalPage)}
          onResetPagination={vm.resetFilters}
        />
      )}
      <FeedbackFilters
        filters={vm.filters}
        seasons={vm.seasons}
        onChange={vm.changeFilters}
      />
      {vm.data && <FeedbackAverages averages={vm.data.averages} />}
      {vm.data?.items.length === 0 ? (
        <p
          className='text-sm text-muted-foreground'
          data-cy='admin-feedback-empty'
        >
          {s.empty}
        </p>
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>{s.date}</TableHead>
              <TableHead>{s.author}</TableHead>
              <TableHead>{s.topic}</TableHead>
              <TableHead>{s.rating}</TableHead>
              <TableHead>{s.message}</TableHead>
              <TableHead>{s.status}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {vm.data?.items.map((item) => (
              <FeedbackRow
                key={item.id}
                item={item}
                onOpen={vm.markRead}
                onStatusChange={(row, status) => void vm.changeStatus(row, status)}
              />
            ))}
          </TableBody>
        </Table>
      )}
    </div>
  )
}
