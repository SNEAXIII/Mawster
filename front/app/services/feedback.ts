import { api, jsonBody } from '@/app/services/utils'

export const FEEDBACK_TOPICS = ['bug', 'improvement', 'confused', 'other'] as const
export type SpontaneousTopic = (typeof FEEDBACK_TOPICS)[number]
export type FeedbackTopic = SpontaneousTopic | 'season_end' | 'onboarding'
export const TOPICS_WITH_AREA: readonly FeedbackTopic[] = ['bug', 'improvement']

export const FEEDBACK_AREAS = [
  'vision_import',
  'roster',
  'alliance',
  'war',
  'defense',
  'tools',
  'other',
] as const
export type FeedbackArea = (typeof FEEDBACK_AREAS)[number]

export const FEEDBACK_STATUSES = ['sent', 'read', 'handled'] as const
export type FeedbackStatus = (typeof FEEDBACK_STATUSES)[number]

export const FEEDBACK_BODY_MAX_LENGTH = 2000

export type FeedbackPromptKind = 'season_end' | 'onboarding_arrived' | 'onboarding_stuck'

export const RATING_CRITERIA = ['rating_ergonomics', 'rating_speed', 'rating_usefulness'] as const
export type RatingCriterion = (typeof RATING_CRITERIA)[number]
export type FeedbackRatings = Partial<Record<RatingCriterion, number | null>>

export interface FeedbackCreate extends FeedbackRatings {
  topic: FeedbackTopic
  area?: FeedbackArea | null
  body?: string | null
  season_id?: string | null
  vision_import_id?: string | null
}

export interface Feedback extends FeedbackRatings {
  id: string
  topic: FeedbackTopic
  area: FeedbackArea | null
  body: string | null
  status: FeedbackStatus
  season_number: number | null
  vision_import_id: string | null
  created_at: string
}

export interface FeedbackPrompt {
  kind: FeedbackPromptKind
  season_id: string | null
  season_number: number | null
  seasons_played: number | null
}

export interface AdminFeedback extends Feedback {
  author_login: string
}

export interface FeedbackRatingAverages {
  ergonomics: number | null
  speed: number | null
  usefulness: number | null
}

export interface PaginatedFeedback {
  items: AdminFeedback[]
  averages: FeedbackRatingAverages
  total: number
  page: number
  size: number
  pages: number
}

export interface AdminFeedbackFilters {
  topic?: FeedbackTopic
  area?: FeedbackArea
  season_id?: string
  status?: FeedbackStatus
  page?: number
  size?: number
}

export const sendFeedback = (payload: FeedbackCreate): Promise<Feedback> =>
  api('/me/feedback', "Erreur lors de l'envoi de l'avis", jsonBody('POST', payload))

export const getMyFeedback = (): Promise<Feedback[]> =>
  api('/me/feedback', 'Erreur lors de la récupération des avis')

export const getFeedbackPrompt = (): Promise<FeedbackPrompt | null> =>
  api('/me/feedback-prompt', 'Erreur lors de la récupération de la demande d’avis')

const promptAction = (action: 'shown' | 'decline', prompt: FeedbackPrompt): Promise<void> =>
  api(
    `/me/feedback-prompt/${action}`,
    'Erreur lors de la mise à jour de la demande d’avis',
    jsonBody('POST', { kind: prompt.kind, season_id: prompt.season_id })
  )

export const markFeedbackPromptShown = (prompt: FeedbackPrompt) => promptAction('shown', prompt)
export const declineFeedbackPrompt = (prompt: FeedbackPrompt) => promptAction('decline', prompt)

export const getAdminFeedback = (filters: AdminFeedbackFilters): Promise<PaginatedFeedback> => {
  const query = new URLSearchParams(
    Object.entries(filters)
      .filter(([, value]) => value !== undefined && value !== '')
      .map(([key, value]) => [key, String(value)])
  )
  return api(`/admin/feedback?${query}`, 'Erreur lors de la récupération des avis')
}

export const getUnreadFeedbackCount = (): Promise<{ count: number }> =>
  api('/admin/feedback/unread-count', 'Erreur lors du comptage des avis')

export const setFeedbackStatus = (id: string, status: FeedbackStatus): Promise<void> =>
  api(
    `/admin/feedback/${id}`,
    "Erreur lors de la mise à jour de l'avis",
    jsonBody('PATCH', { status })
  )
