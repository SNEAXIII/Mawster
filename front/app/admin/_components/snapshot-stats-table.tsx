'use client'

import { useI18n } from '@/app/i18n'
import { formatDate } from '@/app/lib/utils'
import type { AllianceSnapshotStat } from '@/app/services/fight-records'
import { daysSince } from '../_viewmodels/use-snapshot-stats-viewmodel'

type SnapshotStatsTableProps = Readonly<{
  rows: AllianceSnapshotStat[]
  dataCy: string
}>

export function SnapshotStatsTable({ rows, dataCy }: SnapshotStatsTableProps) {
  const { t, locale } = useI18n()
  const kb = t.admin.knowledgeBase
  const columns = [kb.allianceColumn, kb.createdColumn, kb.lastWarColumn, kb.warsColumn]

  return (
    <table
      className='w-full text-sm border rounded-md'
      data-cy={dataCy}
    >
      <thead>
        <tr className='border-b bg-muted/50'>
          {columns.map((label) => (
            <th
              key={label}
              className='text-left px-4 py-2 font-medium'
            >
              {label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((s) => (
          <tr
            key={s.alliance_id}
            className='border-b last:border-0'
          >
            <td className='px-4 py-2'>{s.alliance_name}</td>
            <td className='px-4 py-2'>{formatDate(s.created_at, locale, 'medium')}</td>
            <td className='px-4 py-2'>
              {s.last_war_at ? (
                <>
                  {formatDate(s.last_war_at, locale, 'medium')}{' '}
                  <span className='text-muted-foreground'>
                    ({kb.daysAgo.replace('{{count}}', String(daysSince(s.last_war_at)))})
                  </span>
                </>
              ) : (
                '—'
              )}
            </td>
            <td className='px-4 py-2'>{s.war_count}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
