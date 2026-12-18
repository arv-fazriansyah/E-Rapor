# Rapor Web (Rapor Sekolah) — Design Doc

## Intent & Why
Mengubah aplikasi rapor berbasis spreadsheet (Google Sheets "Aplikasi Rapor") menjadi **website** yang bisa dipakai banyak guru/sekolah. Tujuan utamanya: mempermudah alur kerja rapor yang sama seperti spreadsheet (input data → nilai → deskripsi/catatan otomatis → cetak dokumen), dengan data tersimpan rapi per sekolah/tahun ajaran dan akses akun per guru. Sumber acuan awal: spreadsheet `AKADEMIK - RAPOR KELAS V - GANJIL 2026/2027 (ARVIB)`.

## Goals
- Alur web mengikuti urutan sheet 1–9 spreadsheet.
- 1 sekolah = 1 workspace (data terisolasi), aktivasi pakai kode lisensi.
- 2 peran: **Admin Sekolah** dan **Guru** (akun masing-masing).
- TP disediakan otomatis dari CP resmi (Kepka BSKAP 046/H/KR/2025, sesuai fase/kelas/mapel) sebagai draft; guru bisa pilih/aktifkan, tambah, atau edit manual.
- Nilai menghasilkan deskripsi capaian, jumlah, rank otomatis (pola seperti spreadsheet, berbasis KKM + TP).
- Kokurikuler sesuai aturan: 8 dimensi Profil Lulusan resmi, level **Berkembang/Cakap/Mahir** (Kepka BSKAP 058/H/KR/2025), deskripsi rapor auto (draft, bisa diedit).
- Cetak output sebagai tampilan print/PDF siap cetak (langsung print view): Rapor (maks 2 halaman), Cover (hanya Kelas 1), Piagam/Sertifikat, Rekap Nilai, Daftar Penyerahan Rapor.
- Import data siswa dari file Dapodik (`daftar_pd-*.xlsx`) oleh Admin.
- **UI v1 sederhana/polosan** (default browser, tanpa styling custom/desain visual dulu). Fokus fungsi dulu; desain/branding menyusul.

## Non-Goals (v1)
- Payment gateway / pembelian self-serve di dalam aplikasi (aktivasi manual kode lisensi).
- Integrasi API Dapodik/PMM real-time (import lewat file; TP dari paket data kurasi CP/ATP resmi).
- Aplikasi mobile native.
- Fitur di luar alur rapor (absensi harian penuh, LMS, dll.) kecuali yang sudah dipetakan.

## Anti-Goals (gagal walau "jalan")
- Data antar sekolah tercampur.
- TP/nilai/deskripsi "mengarang" tanpa sumber (TP harus bersumber CP/rujukan resmi dan bisa diverifikasi guru).
- Output rapor tidak sesuai struktur resmi (komponen rapor/Kokurikuler salah) atau melebihi 2 halaman rapor.
- Guru harus mengisi ulang identitas sekolah yang sama.

## Constraints / Acuan Regulasi
- CP: Kepka BSKAP No. 046/H/KR/2025 (perubahan atas 032/H/KR/2024), dasar Permendikdasmen 13/2025 (perubahan Permendikbudristek 12/2024). Cek pembaruan (mis. Kepka 020/2026) saat kurasi data. Fase SD: A (I–II), B (III–IV), C (V–VI).
- TP diturunkan dari CP; contoh ATP/TP rujukan resmi: Ruang GTK/PMM "Inspirasi ATP". TP di app = draft terkurasi dari CP/ATP resmi + editable guru.
- Kokurikuler: Panduan Kokurikuler Kemendikdasmen 2025. 8 dimensi Profil Lulusan: (1) Keimanan & ketakwaan kepada Tuhan YME, (2) Kewargaan, (3) Penalaran kritis, (4) Kreativitas, (5) Kolaborasi, (6) Kemandirian, (7) Kesehatan, (8) Komunikasi. Rapor memuat deskripsi kokurikuler (gabungan per semester). Level penilaian: Berkembang/Cakap/Mahir (Kepka BSKAP 058/H/KR/2025).
- Format rapor minimal memuat komponen rapor Kurikulum Merdeka (identitas, mapel, nilai, capaian kompetensi, kokurikuler, ekstrakurikuler, ketidakhadiran, catatan wali kelas, tanggapan ortu, tanda tangan). Keputusan naik kelas hanya semester Genap.
- Template visual acuan: cover & rapor Google Docs yang diberikan user (placeholder mail-merge); sertifikat Google Slides A4 landscape.

## Approaches Considered
1. **Web app (dipilih)** — frontend+backend+DB, auth, multi-tenant per sekolah, generate PDF/print view server-side atau client-print dari HTML. Memenuhi semua kebutuhan (akun, banyak guru, workspace, cetak). 
2. **Spreadsheet + Apps Script yang diperbaiki** — paling dekat dengan kondisi sekarang, tapi lemah untuk multi-akun/guru, isolasi data sekolah, lisensi, dan UX upload Dapodik/print flow. Tidak cocok target "dijual ke sekolah, banyak guru".
3. **Aplikasi desktop/offline** — sulit distribusi/update/lisensi multi-sekolah.

Dipilih (1) karena satu-satunya yang cocok dengan model workspace + akun guru + lisensi + cetak terstandar. (Pendekatan implementasi spesifik/stack adalah keputusan builder; batasan: web app, PDF/print view, simpan data persisten.)

## Design (disepakati)

### Peran & Akses
- **Admin Sekolah**: aktivasi kode lisensi; onboarding identitas sekolah (NPSN, nama, email, alamat, desa, kecamatan, kabupaten, kepala sekolah+NIP) sekali; upload data siswa Dapodik per tahun ajaran (rombel otomatis dari kolom "Rombel Saat Ini"); set tanggal rapor per semester; bagikan token kelas per rombel. Tanda tangan/cap default kosong (guru yang upload).
- **Guru**: akun sendiri (email+password). Login → pilih tahun ajaran + rombel → masukkan token kelas (klaim kelas, sekali). Isi data wali kelas (nama+NIP) per kelas. Kelola alur rapor kelasnya.

### Alur Data (mengikuti sheet)
1. **SEKOLAH (Admin, sekali):** NPSN, Nama Sekolah, Email, Alamat, Desa, Kecamatan, Kabupaten, Kepala Sekolah, NIP KS.
2. **Kelas/Tahun Ajaran (Admin buat konteks, Guru lengkapi):** Tahun Pelajaran, Kelas/Rombel (otomatis dari Dapodik), Semester (Ganjil/Genap), Tanggal Rapor (Admin, per semester), Wali Kelas+NIP (Guru).
3. **MAPEL (Guru):** daftar mapel default per fase/jenjang (aktif/nonaktif), KKM satu nilai untuk semua mapel, daftar ekstrakurikuler (aktif/nonaktif, bisa tambah). Mapel default meliputi muatan wajib + pilihan Seni + muatan lokal (contoh: PAIBP, PKn, B.IND, MTK, IPAS, PJOK, B.ING, SENI RUPA/TARI/TEATER/MUSIK, KKA, B.SUN, RBS, PLH).
4. **SISWA (Admin import, Guru pakai):** Admin upload `daftar_pd-*.xlsx` (format Dapodik: header baris 5, data baris 8) per tahun ajaran; sistem validasi header & preview; impor ke master siswa sekolah + deteksi rombel. Mapping: NIPD→NIS, Nama, NISN, JK→L/P, Tempat+Tgl Lahir→TTL, Agama, Alamat/RT/RW/Dusun/Kelurahan/Kecamatan, Ayah/Ibu+Pekerjaan, Rombel Saat Ini. Guru pilih rombel → siswa masuk kelas; guru lengkapi manual (nama panggilan, absen S/I/A, pendidikan sebelumnya, dll.).
5. **NILAI (Guru):** input nilai angka per siswa per mapel aktif. Otomatis: JUMLAH, RANK, deskripsi capaian per mapel (predikat baik/cukup/perlu bimbingan berdasar KKM + TP terpilih; pola kalimat seperti spreadsheet, editable). Kosong → "Belum input nilai".
6. **TP (sumber nilai/deskripsi):** sistem sediakan TP draft otomatis dari CP resmi (fase/kelas/mapel, versi tercatat). Guru pilih TP yang dipakai semester ini; bisa tambah/edit manual.
7. **CATATAN (Guru):** tidak ada menu kepribadian. Catatan wali kelas di-generate otomatis (draft, editable) dari data: mapel kuat/lemah, jumlah/rank, kehadiran S/I/A, status naik kelas. Field "naik kelas/tinggal/lulus" hanya tampil semester Genap.
8. **KOKURIKULER (Guru):** tema kegiatan per semester. Dimensi dipilih dari 8 dimensi Profil Lulusan resmi (fixed list). Capaian per siswa per dimensi: **Berkembang/Cakap/Mahir** (+ catatan opsional). Deskripsi kokurikuler rapor di-generate otomatis (draft, editable) mencakup dimensi tercapai; 1 deskripsi gabungan per siswa per semester.
9. **SERTIFIKAT (Guru, template oleh Admin/Guru):** A4 landscape. Template: background (ubah + opacity), logo kab/kota (default Kab. Bandung Barat), logo sekolah (default kosong), teks editable + placeholder, tanda tangan+cap upload (default kosong, guru upload masing-masing), nomor sertifikat pola/auto-increment. Guru pilih penerima + kategori juara (preset atau ketik).
10. **CETAK (Guru):** tombol Cetak membuka print view/PDF siap cetak (Ctrl+P). Output: **Rapor** (maks 2 halaman, template sesuai acuan), **Cover** (hanya menu Kelas 1), **Piagam/Sertifikat**, **Rekap Nilai** (semua siswa x mapel), **Daftar Penyerahan Rapor** (PDF daftar tanda terima). Download per siswa / massal (ZIP) boleh untuk PDF.
11. **PENYERAHAN RAPOR:** daftar cetak PDF (No, NISN, Nama, Tanggal Penyerahan, Tanda Tangan) per kelas/semester.

### Keputusan Teknis (call builder, disepakati sebagai batasan)
- Web app modern (1 repo/project), data persisten (DB), auth akun.
- **Deploy target: Cloudflare free tier** (Rp0) — Pages + Functions/Workers, D1 (DB), R2 (upload logo/ttd/cap/background seperlunya), domain `*.pages.dev`. Rancang agar tetap dalam batas free tier.
- Cetak/PDF: **HTML print view** (CSS `@media print`, A4) dibuka di browser + `window.print()`/Save as PDF (tanpa layanan PDF berbayar server-side).
- Data TP CP/ATP dikemas sebagai dataset terkurasi berversi (seed) + generator draft dari CP; sumber/versi disimpan.
- Validasi import Dapodik by header; toleransi variasi kecil kolom.

## Out of Scope / Risiko
- Ketersediaan paket TP lengkap semua mapel/fase butuh kurasi awal dari sumber resmi (risiko konten, bukan kode). Mitigasi: seed Fase C dulu (kelas V-VI) + generator draft + input manual.
- Desain visual final rapor/sertifikat harus cocok cetak A4; perlu verifikasi print.
- Keamanan akun/token kelas (token sekali pakai/rotatable) perlu ditangani saat implementasi.

## Acceptance (v1)
- Admin bisa aktivasi workspace, isi identitas sekolah, upload Dapodik per tahun ajaran, set tanggal rapor, bagikan token kelas.
- Guru bisa klaim kelas, isi mapel/KKM, memilih/menginput TP, input nilai, dapat deskripsi+jumlah+rank otomatis.
- Catatan guru auto-generate (editable); naik kelas hanya Genap.
- Kokurikuler: 8 dimensi fixed, level B/C/M, deskripsi auto.
- Sertifikat bisa dihasilkan dari template (A4 landscape) dengan data siswa+kategori.
- Rapor PDF/print view maks 2 halaman, cover hanya kelas 1, rekap nilai & daftar penyerahan bisa dicetak.
- Data terisolasi per sekolah.