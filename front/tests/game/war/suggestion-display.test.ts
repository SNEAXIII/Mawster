import { describe, expect, it } from 'vitest'
import {
  compressRanges,
  firstView,
  formatRate,
  formatReferenceFight,
} from '@/app/game/war/_components/suggestion-display'
import type { SuggestedAttacker } from '@/app/services/war'

const reference = {
  is_imported: false,
  attacker_stars: 7,
  attacker_rank: 5,
  attacker_ascension: 3,
  defender_stars: 7,
  defender_rank: 5,
  defender_ascension: 0,
}

const item = (id: string, success_rate: number, available = true): SuggestedAttacker => ({
  champion_id: id,
  champion_name: id,
  champion_alias: null,
  champion_class: 'Mystic',
  image_url: null,
  is_saga_attacker: false,
  is_saga_defender: false,
  success_rate,
  fight_count: 1,
  ko_count: 0,
  node_fight_count: 1,
  seasons: [],
  tiers: [],
  reference_fight: reference,
  synergy_carriers: [],
  prefights: [],
  players: [
    {
      game_account_id: 'acc',
      game_pseudo: 'Bob',
      champion_user_id: id,
      rarity: '7r5',
      ascension: 0,
      signature: 0,
      attack_preference: 'neutral',
      has_fought: false,
      unavailable_reason: available ? null : 'banned',
    },
  ],
})

const ids = (items: SuggestedAttacker[]) => items.map((i) => i.champion_id).join('')

describe('firstView', () => {
  it('stops at the fifth available champion, greyed ones not counted', () => {
    const items = [
      item('a', 100),
      item('b', 99, false),
      { ...item('c', 98), players: [] },
      ...['d', 'e', 'f', 'g'].map((id) => item(id, 90)),
      item('h', 85, false),
      item('i', 80),
    ]
    expect(ids(firstView(items))).toBe('abcdefg')
  })

  it('keeps 70 and drops anything below', () => {
    expect(ids(firstView([item('a', 70), item('b', 69.9), item('c', 0, false)]))).toBe('a')
  })
})

describe('formatting', () => {
  it('compresses consecutive numbers', () => {
    expect(compressRanges('S', [62, 65, 66, 67])).toBe('S62, S65-67')
    expect(compressRanges('T', [1, 2, 4])).toBe('T1-2, T4')
    expect(compressRanges('T', [])).toBe('')
  })

  it('rounds the rate down', () => {
    expect(formatRate((299 / 300) * 100)).toBe('99 %')
    expect(formatRate(100)).toBe('100 %')
  })

  it('labels both copies, or nothing without ranks', () => {
    expect(formatReferenceFight(reference)).toBe('7r5a3 vs 7r5')
    expect(formatReferenceFight({ ...reference, defender_rank: null })).toBeNull()
  })
})
