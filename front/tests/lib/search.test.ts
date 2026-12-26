import { describe, expect, it } from 'vitest'
import { matchesSearch, normalizeSearch } from '@/app/lib/search'

describe('normalizeSearch', () => {
  it.each([
    ['Ant-Man', 'antman'],
    ["Chee'ilth", 'cheeilth'],
    [' Doctor Doom ', 'doctordoom'],
    ['Ægon', 'aegon'],
  ])('folds %j to %j', (value, expected) => {
    expect(normalizeSearch(value)).toBe(expected)
  })
})

describe('matchesSearch', () => {
  it.each([
    ['antman', 'Ant-Man'],
    ['ant man', 'Ant-Man'],
    ['Cheeilth', "Chee'ilth"],
  ])('finds %j in %j', (query, name) => {
    expect(matchesSearch(query, name)).toBe(true)
  })

  it('matches every field on a query with no letter', () => {
    expect(matchesSearch(" - '", 'Hercules')).toBe(true)
  })

  it('checks every field and skips the empty ones', () => {
    expect(matchesSearch('herc', 'Hercules', null)).toBe(true)
    expect(matchesSearch('zeus', 'Hercules', undefined, 'son of zeus')).toBe(true)
    expect(matchesSearch('thor', 'Hercules', null)).toBe(false)
  })
})
