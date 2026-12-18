import { describe, it, expect } from 'vitest'
import * as XLSX from 'xlsx'
import { parseDapodik } from '../src/lib/dapodik'

function makeWorkbook() {
  const aoa: any[][] = []
  aoa[0] = ['Daftar Peserta Didik']
  aoa[1] = ['SD NEGERI KANANGASARI']
  aoa[2] = ['Kecamatan Kec. Cikalongwetan']
  aoa[3] = ['Tanggal Unduh: 2026-10-09', null, 'Pengunduh: Admin']
  aoa[4] = ['No', 'Nama', 'NIPD', 'JK', 'NISN', 'Tempat Lahir', 'Tanggal Lahir', 'NIK', 'Agama', 'Alamat', 'RT', 'RW', 'Dusun', 'Kelurahan', 'Kecamatan', 'Kode Pos', 'Jenis Tinggal', 'Alat Transportasi', 'Telepon', 'HP', 'E-Mail', 'SKHUN', 'Penerima KPS', 'No. KPS', 'Data Ayah', null, null, null, null, null, 'Data Ibu', null, null, null, null, null, 'Data Wali', null, null, null, null, null, 'Rombel Saat Ini']
  aoa[5] = [null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, 'Nama', 'Tahun Lahir', 'Jenjang Pendidikan', 'Pekerjaan', 'Penghasilan', 'NIK', 'Nama', 'Tahun Lahir', 'Jenjang Pendidikan', 'Pekerjaan', 'Penghasilan', 'NIK', 'Nama', 'Tahun Lahir', 'Jenjang Pendidikan', 'Pekerjaan', 'Penghasilan', 'NIK', null]
  aoa[6] = []
  aoa[7] = [1, 'ADAM NUR RASYID', '222301001', 'L', '3167455714', 'BANDUNG BARAT', '2016-05-25', '3217', 'Islam', 'KP CIBITUNG', '2', '1', 'SATU', 'Kanangasari', 'Kec. Cikalongwetan', '40556', 'Bersama orang tua', 'Jalan kaki', null, null, null, null, null, null, 'UNDI', '1967', 'SD', 'Buruh', '<1jt', '3217', 'ADE', '1986', 'Tidak sekolah', 'Lainnya', '0', '3217', null, null, null, null, null, null, 'Kelas 5']
  aoa[8] = [2, 'AQILA NURUL AINA', '222301008', 'P', '3156222580', 'BANDUNG BARAT', '2015-12-14', '3217', 'Islam', 'KP CISELA', '1', '10', 'II', 'Kanangasari', 'Kec. Cikalongwetan', '40556', 'Bersama orang tua', 'Jalan kaki', null, null, null, null, null, null, 'AYAH AQILA', '1980', 'SMA', 'Wiraswasta', '', '', 'IBU AQILA', '1982', 'SMA', 'Tidak bekerja', '', '', null, null, null, null, null, null, 'Kelas 5']
  const ws = XLSX.utils.aoa_to_sheet(aoa)
  const wb = XLSX.utils.book_new()
  XLSX.utils.book_append_sheet(wb, ws, 'Daftar Peserta Didik')
  return wb
}

describe('parseDapodik', () => {
  it('parses rows and rombels from Dapodik export', () => {
    const wb = makeWorkbook()
    const buf = XLSX.write(wb, { type: 'array', bookType: 'xlsx' })
    const res = parseDapodik(buf as ArrayBuffer)
    expect(res.rows).toHaveLength(2)
    expect(res.rows[0].name).toBe('ADAM NUR RASYID')
    expect(res.rows[0].nis).toBe('222301001')
    expect(res.rows[0].nisn).toBe('3167455714')
    expect(res.rows[0].jk).toBe('L')
    expect(res.rows[0].rombel).toBe('Kelas 5')
    expect(res.rows[0].fatherName).toBe('UNDI')
    expect(res.rows[0].motherName).toBe('ADE')
    expect(res.rombels).toEqual(['Kelas 5'])
  })

  it('throws for unknown format', () => {
    const wb = XLSX.utils.book_new()
    const ws = XLSX.utils.aoa_to_sheet([['foo', 'bar'], [1, 2]])
    XLSX.utils.book_append_sheet(wb, ws, 'Sheet1')
    const buf = XLSX.write(wb, { type: 'array', bookType: 'xlsx' })
    expect(() => parseDapodik(buf as ArrayBuffer)).toThrow('FORMAT_DAPODIK_TIDAK_DIKENAL')
  })
})
