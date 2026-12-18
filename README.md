# Rapor Web (v1)

Web app rapor sekolah (v1, UI polosan bawaan browser) — scaffold Cloudflare Pages + Functions (Hono) + D1.

## Fitur v1
- Auth admin/guru (email+password), lisensi via env `LICENSE_CODES` (default: `RAPOR-DEMO-2026`)
- Admin: identitas sekolah, buat tahun ajaran, import Dapodik (`daftar_pd-*.xlsx`) → rombel+token kelas otomatis
- Guru: klaim kelas pakai token, setup mapel default + KKM, input nilai
- Auto: jumlah, rank, deskripsi capaian (draft dari TP/KKM), generate catatan wali kelas
- Cetak (print view/PDF browser): Rekap Nilai, Rapor per siswa (A4)

## Jalankan lokal (Windows/PowerShell)
```powershell
cd C:\Users\Fazriansyah\Project-AI\rapor-web
npm install
npm run db:migrate:local
npm run build
npx wrangler pages dev dist
```
Buka URL yang ditampilkan (biasanya `http://127.0.0.1:8788`).

## Catatan
- Jangan commit/deploy tanpa persetujuan. Target deploy: Cloudflare free tier (`*.pages.dev`).
- Import Dapodik memakai header baris berisi `Nama` + `NIPD` + `Rombel Saat Ini`.
- UI sengaja polosan (default browser) sesuai permintaan v1.
