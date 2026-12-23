import type { Perspective } from '@/app/components/statistics/member-champion-chart'
import { api } from '@/app/services/utils'

// Mirrors NOT_FOUGHT_KOS in api/src/dto/alliance/war/dto_statistic.py.
export const NOT_FOUGHT_KOS = 3

export interface PlayerSeasonStats {
  id: string
  game_pseudo: string
  alliance_group: number | null
  total_kos: number
  total_fights: number
  total_fights_weighted: number
  total_assists: number
  total_times_helped: number
  total_miniboss: number
  total_boss: number
  total_not_fought: number
  ratio: number
  wars_participated: number
  avg_fights_per_war: number
  avg_boss_miniboss_per_war: number
  is_current_member: boolean
}

export async function getCurrentSeasonStatistics(
  allianceId: string,
  warId?: string,
  seasonId?: string
): Promise<PlayerSeasonStats[]> {
  const params = new URLSearchParams()
  if (seasonId) params.set('season_id', seasonId)
  if (warId) params.set('war_id', warId)
  const query = params.toString() ? `?${params.toString()}` : ''
  return api(`/statistics/current_season/${allianceId}${query}`, 'Failed to load season statistics')
}

export interface ChampionUsageItem {
  champion_id: string
  champion_name: string
  fight_count: number
  total_kos: number
  image_url: string | null
}

export async function getChampionUsage(
  allianceId: string,
  gameAccountId?: string,
  warId?: string,
  allianceGroup?: number,
  deathless?: boolean,
  perspective?: Perspective,
  seasonId?: string
): Promise<ChampionUsageItem[]> {
  const params = new URLSearchParams()
  if (seasonId) params.set('season_id', seasonId)
  if (gameAccountId) params.set('game_account_id', gameAccountId)
  if (warId) params.set('war_id', warId)
  if (allianceGroup !== undefined) params.set('alliance_group', String(allianceGroup))
  if (deathless) params.set('deathless', 'true')
  if (perspective === 'defender') params.set('perspective', 'defender')
  const query = params.toString() ? `?${params.toString()}` : ''
  return api(`/statistics/champion-usage/${allianceId}${query}`, 'Failed to load champion usage')
}

export interface WarBattlegroupDeaths {
  battlegroup: number
  deaths: number
}

export interface SeasonWarStats {
  war_id: string
  war_number: number
  opponent_name: string
  win: boolean | null
  opponent_deaths: number | null
  total_deaths: number
  battlegroups: WarBattlegroupDeaths[]
}

export async function getSeasonWarStats(
  allianceId: string,
  seasonId?: string
): Promise<SeasonWarStats[]> {
  const query = seasonId ? `?season_id=${seasonId}` : ''
  return api(
    `/statistics/season-wars/${allianceId}${query}`,
    'Failed to load season war statistics'
  )
}
