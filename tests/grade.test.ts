import { describe, it, expect } from 'vitest'
import { predicate, buildDescription, calcTotalRank } from '../src/lib/grade'

describe('predicate', () => {
  it('returns belum for null', () => {
    expect(predicate(null, 60)).toBe('belum')
  })
  it('returns baik for high score', () => {
    expect(predicate(85, 60)).toBe('baik')
  })
  it('returns cukup for mid score', () => {
    expect(predicate(65, 60)).toBe('cukup')
  })
  it('returns perlu_bimbingan for low score', () => {
    expect(predicate(55, 60)).toBe('perlu_bimbingan')
  })
})

describe('buildDescription', () => {
  it('returns belum input for null', () => {
    expect(buildDescription(null, 60, { high: 'TP1', low: 'TP2' })).toBe('Belum input nilai!')
  })
  it('mentions TP for good score', () => {
    const d = buildDescription(85, 60, { high: 'membaca', low: 'menulis' })
    expect(d.toLowerCase()).toContain('baik')
    expect(d).toContain('membaca')
  })
})

describe('calcTotalRank', () => {
  it('ranks by total desc and ties share rank', () => {
    const r = calcTotalRank([
      { studentId: 'a', scores: [80, 80] },
      { studentId: 'b', scores: [90, 90] },
      { studentId: 'c', scores: [80, 80] },
    ])
    expect(r.get('b')).toEqual({ total: 180, rank: 1 })
    expect(r.get('a')).toEqual({ total: 160, rank: 2 })
    expect(r.get('c')).toEqual({ total: 160, rank: 2 })
  })
})
