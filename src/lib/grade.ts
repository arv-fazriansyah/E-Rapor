export type Predikat = 'baik' | 'cukup' | 'perlu_bimbingan' | 'belum'

export function predicate(score: number | null, kkm: number): Predikat {
  if (score === null || score === undefined || Number.isNaN(score)) return 'belum'
  const interval = Math.round((100 - kkm) / 3)
  const baikMin = kkm + interval // matches spreadsheet: > Q5 (kkm+interval) => baik
  const cukupMin = kkm // > Q6 (kkm) => cukup
  if (score > baikMin) return 'baik'
  if (score > cukupMin) return 'cukup'
  return 'perlu_bimbingan'
}

export function buildDescription(
  score: number | null,
  kkm: number,
  tps: { high: string; low: string },
): string {
  const p = predicate(score, kkm)
  if (p === 'belum') return 'Belum input nilai!'
  if (p === 'baik') {
    return `Menunjukkan penguasaan yang baik dalam ${tps.high}.`
  }
  if (p === 'cukup') {
    return `Menunjukkan penguasaan yang cukup dalam ${tps.high}, perlu peningkatan dalam ${tps.low}.`
  }
  return `Perlu bimbingan dalam ${tps.low}.`
}

export function calcTotalRank(
  rows: { studentId: string; scores: (number | null)[] }[],
): Map<string, { total: number; rank: number }> {
  const totals = rows.map((r) => ({
    studentId: r.studentId,
    total: r.scores.reduce((sum: number, s) => sum + (s ?? 0), 0),
  }))
  const sorted = [...totals].sort((a, b) => b.total - a.total)
  const rankById = new Map<string, { total: number; rank: number }>()
  let prevTotal: number | null = null
  let prevRank = 0
  sorted.forEach((item, idx) => {
    const rank = prevTotal !== null && item.total === prevTotal ? prevRank : idx + 1
    prevTotal = item.total
    prevRank = rank
    rankById.set(item.studentId, { total: item.total, rank })
  })
  return rankById
}
