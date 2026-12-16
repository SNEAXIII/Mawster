import type { FeedbackArea } from '@/app/services/feedback'

const AREA_BY_PREFIX: [string, FeedbackArea][] = [
  ['/game/account', 'roster'],
  ['/game/alliances', 'alliance'],
  ['/game/war', 'war'],
  ['/game/defense', 'defense'],
  ['/tools', 'tools'],
]

/** The part of the app a page belongs to, to prefill a bug report. */
export function areaFromPath(pathname: string): FeedbackArea {
  return AREA_BY_PREFIX.find(([prefix]) => pathname.startsWith(prefix))?.[1] ?? 'other'
}
