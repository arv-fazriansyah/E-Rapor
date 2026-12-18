import * as XLSX from 'xlsx'

export type DapodikRow = {
  name: string
  nis: string
  nisn: string
  jk: string
  birthPlace: string
  birthDate: string
  religion: string
  address: string
  rt: string
  rw: string
  hamlet: string
  village: string
  district: string
  fatherName: string
  motherName: string
  fatherJob: string
  motherJob: string
  rombel: string
}

export type DapodikParseResult = {
  schoolName?: string
  downloadedAt?: string
  rows: DapodikRow[]
  rombels: string[]
}

export function schoolYearLabelFromDate(dateStr?: string): string {
  const d = dateStr ? new Date(dateStr) : new Date()
  const valid = !isNaN(d.getTime()) ? d : new Date()
  const month = valid.getMonth() + 1 // 1-12
  const year = valid.getFullYear()
  const start = month >= 7 ? year : year - 1
  return `${start}/${start + 1}`
}

function cell(v: unknown): string {
  if (v === null || v === undefined) return ''
  return String(v).trim()
}

export function parseDapodik(buffer: ArrayBuffer): DapodikParseResult {
  const wb = XLSX.read(buffer, { type: 'array' })
  const sheetName = wb.SheetNames[0]
  const ws = wb.Sheets[sheetName]
  const aoa = XLSX.utils.sheet_to_json<any[]>(ws, { header: 1, defval: '' }) as any[][]

  // find header row: contains "Nama" and "NIPD"
  let headerIdx = -1
  for (let i = 0; i < Math.min(aoa.length, 20); i++) {
    const row = (aoa[i] || []).map(cell)
    if (row.includes('Nama') && row.includes('NIPD')) {
      headerIdx = i
      break
    }
  }
  if (headerIdx === -1) throw new Error('FORMAT_DAPODIK_TIDAK_DIKENAL')

  const header = (aoa[headerIdx] || []).map(cell)
  const sub = (aoa[headerIdx + 1] || []).map(cell)

  const col = (name: string) => header.findIndex((h) => h === name)
  const colSub = (name: string, after: number) => {
    for (let i = after; i < sub.length; i++) if (sub[i] === name) return i
    return -1
  }

  const nama = col('Nama')
  const nipd = col('NIPD')
  const nisn = col('NISN')
  const jk = col('JK')
  const tempat = col('Tempat Lahir')
  const tgl = col('Tanggal Lahir')
  const agama = col('Agama')
  const alamat = col('Alamat')
  const rt = col('RT')
  const rw = col('RW')
  const dusun = col('Dusun')
  const kel = col('Kelurahan')
  const kec = col('Kecamatan')
  const rombel = col('Rombel Saat Ini')

  const ayahStart = col('Data Ayah')
  const ibuStart = col('Data Ibu')
  const ayahNama = ayahStart >= 0 ? colSub('Nama', ayahStart) : -1
  const ayahJob = ayahStart >= 0 ? colSub('Pekerjaan', ayahStart) : -1
  const ibuNama = ibuStart >= 0 ? colSub('Nama', ibuStart) : -1
  const ibuJob = ibuStart >= 0 ? colSub('Pekerjaan', ibuStart) : -1

  if (nama < 0 || nipd < 0) throw new Error('FORMAT_DAPODIK_TIDAK_DIKENAL')

  // school name + download date heuristic from first rows
  let schoolName: string | undefined
  let downloadedAt: string | undefined
  for (let i = 0; i < headerIdx; i++) {
    const row = (aoa[i] || []).map(cell)
    const joined = row.filter(Boolean).join(' ')
    const v = cell((aoa[i] || [])[0])
    if (!schoolName && v && /SD|SMP|SMA|MI|MTS|MA/i.test(v)) { schoolName = v }
    const m = joined.match(/Tanggal\s*Unduh\s*:\s*(\d{4}-\d{2}-\d{2})/)
    if (m) downloadedAt = m[1]
  }

  const rows: DapodikRow[] = []
  for (let i = headerIdx + 2; i < aoa.length; i++) {
    const r = aoa[i] || []
    const name = cell(r[nama])
    if (!name) continue
    // skip if this is a subheader repeat
    if (name === 'Nama') continue
    rows.push({
      name,
      nis: cell(r[nipd]),
      nisn: cell(r[nisn]),
      jk: cell(r[jk]).toUpperCase(),
      birthPlace: cell(r[tempat]),
      birthDate: cell(r[tgl]),
      religion: cell(r[agama]),
      address: cell(r[alamat]),
      rt: cell(r[rt]),
      rw: cell(r[rw]),
      hamlet: cell(r[dusun]),
      village: cell(r[kel]),
      district: cell(r[kec]),
      fatherName: ayahNama >= 0 ? cell(r[ayahNama]) : '',
      motherName: ibuNama >= 0 ? cell(r[ibuNama]) : '',
      fatherJob: ayahJob >= 0 ? cell(r[ayahJob]) : '',
      motherJob: ibuJob >= 0 ? cell(r[ibuJob]) : '',
      rombel: rombel >= 0 ? cell(r[rombel]) : '',
    })
  }

  const rombels = Array.from(new Set(rows.map((r) => r.rombel).filter(Boolean)))
  return { schoolName, downloadedAt, rows, rombels }
}
