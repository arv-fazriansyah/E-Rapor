# Rapor Web - Backend Rust Worker (Design)

**Date:** 2026-12-19
**Status:** Draft (menunggu persetujuan)

## Intent / Why
- Pindahkan backend dari TypeScript + Hono (Cloudflare Pages Functions) ke **Rust**.
- API tetap bisa dipakai oleh frontend yang ada tanpa ubah kontrak endpoint.
- Deployment tetap di ekosistem Cloudflare; target runtime API: **Cloudflare Worker (Rust/WASM)**.

## Goals
- Full rewrite semua endpoint `/api/*` yang ada saat ini ke Rust dengan kontrak request/response yang kompatibel.
- Frontend React/Vite tetap di Cloudflare Pages.
- Tetap pakai D1 database/binding yang sama (`DB`) dan migrasi schema yang sudah ada.
- Build/dev/deploy terdokumentasi dan bisa dijalankan lokal.

## Non-goals
- Tidak mengubah UI/flow frontend (kecuali penyesuaian kecil jika kontrak API benar-benar perlu).
- Tidak mengubah schema bisnis/data model kecuali bug fix kecil yang diperlukan.
- Tidak menambah fitur produk baru selama migrasi.
- Tidak push/deploy otomatis.

## Anti-goals
- Jangan membuat dua backend aktif dengan perilaku berbeda.
- Jangan memecah kontrak API tanpa alasan kuat.
- Jangan menyimpan secret di repo.

## Constraints
- Runtime target: Cloudflare Worker (Rust compiled to WASM via `workers-rs`/`wrangler`).
- Frontend tetap di Pages (`pages_build_output_dir = dist`).
- D1 tetap sumber data utama.
- Perlu mendukung auth session cookie, NPSN lookup eksternal, import XLSX Dapodik, kalkulasi nilai, generate catatan, print HTML.
- Windows dev environment (PowerShell), wrangler sudah ada.

## Current State (ringkas)
- API TS: `src/api/app.ts` (±30 endpoint).
- Entry Pages Functions: `functions/api/[[path]].ts` mem-proxy ke Hono app.
- DB schema Drizzle: `src/db/schema.ts`, migrasi di `drizzle/migrations`.
- Logic penting: `src/lib/dapodik.ts`, `src/lib/grades.ts`, `src/lib/password.ts`, `src/lib/ids.ts`, `src/lib/templates.ts`.
- Frontend memanggil same-origin `/api/...`.

## Approaches Considered

### A. Pages frontend + Rust Worker API terpisah, same-origin `/api/*` via Service Binding (dipilih)
- Frontend tetap di Pages.
- API Rust di Worker terpisah (`workers/rapor-api-rust/` di repo ini).
- Pages Functions/route meneruskan `/api/*` ke Worker (service binding) saat prod; dev pakai proxy ke worker lokal.
- **Tradeoff:** ada sedikit wiring deploy/dev, tapi kontrak same-origin tetap, tanpa CORS, frontend hampir tidak berubah.
- **Kenapa dipilih:** paling bersih untuk “Rust Worker” sambil mempertahankan Pages.

### B. Rust Worker dipanggil langsung dari frontend (URL berbeda)
- Frontend fetch ke URL worker lain.
- **Tradeoff:** sederhana secara runtime, tapi butuh CORS, config base URL env, dan risiko beda origin/cookie.
- **Tidak dipilih:** lebih banyak perubahan frontend dan risiko auth cookie.

### C. Rust di dalam Pages Functions langsung
- **Tradeoff:** secara teori mungkin (WASM), tapi tidak natural untuk workflow Pages Functions TS.
- **Tidak dipilih:** setup lebih ribet/rapuh; opsi A lebih jelas.

## Chosen Design (Approach A)

### Struktur
- `workers/rapor-api-rust/` (baru)
  - `Cargo.toml`, `wrangler.toml` (worker), `src/lib.rs` (+ modul)
  - modul: `routes/`, `db/`, `auth/`, `dapodik/`, `grades/`, `templates/`, `http/`
- Frontend tetap di root project (`src/web`, Vite build ke `dist`).
- `functions/api/[[path]].ts` diubah untuk meneruskan request `/api/*` ke service binding Worker Rust (bukan import Hono app TS).

### Routing / Kontrak
- Pertahankan path+method+shape JSON yang dipakai frontend saat ini.
- Endpoint awal yang harus sama:
  - auth: `/api/auth/register-admin`, `/login`, `/class-login`, `/reset-password`, `/logout`, `/api/me`
  - master: `/api/school-lookup`, `/api/school`, `/api/school-years` (+delete), `/api/classes` (+claim/students/subjects/grades/tps/notes)
  - import: `/api/import/students` (multipart XLSX)
  - print: `/api/print/rekap/:classId`, `/api/print/rapor/:classId/:classStudentId`
  - health: `/api/health`

### Data / D1
- Gunakan D1 binding `DB` yang sama.
- Pertahankan schema/migrasi SQL existing (`drizzle/migrations`) sebagai sumber kebenaran.
- Query SQL eksplisit di Rust (prepared statements). Tidak wajib memakai Drizzle di sisi Rust.

### Auth
- Session cookie `sid` seperti sekarang.
- Password hashing kompatibel (PBKDF2 format yang ada) agar user lama tetap bisa login; untuk hash baru gunakan format yang sama.
- Reset password (NPSN + kode lisensi) sesuai perilaku saat ini.

### Fitur khusus
- **NPSN lookup:** Worker Rust melakukan fetch server-side ke API Belajar.id.
- **Import XLSX:** parse multipart + baca XLSX di Rust (`calamine`/crate setara) dan jalankan logika upsert/mutasi seperti TS.
- **Print:** render HTML string (template Rust) dengan output setara.

### Dev / Deploy
- Dev: jalankan Worker Rust (`wrangler dev`) dan Vite/Pages dev; proxy `/api` ke worker lokal.
- Deploy: deploy Worker Rust (`wrangler deploy`) + deploy Pages; binding Pages→Worker untuk `/api/*`.
- Env/secrets: `LICENSE_CODES` dsb lewat wrangler vars/secrets (bukan hardcode).

## Migration Plan (high level)
1. Scaffold worker Rust + health endpoint + D1 binding.
2. Port auth/session/password + school lookup.
3. Port school/year/class/student/subject/tp/grade/notes endpoints.
4. Port import XLSX (paling berisiko) dengan test fixture.
5. Port print HTML.
6. Switch Pages function proxy ke service binding; verifikasi end-to-end lokal.
7. Hapus/arsipkan backend TS lama setelah parity terverifikasi.

## Risks / Mitigations
- **Parity bug:** mitigasi dengan checklist endpoint + uji manual flow utama + test kalkulasi/import.
- **XLSX parsing beda:** mitigasi dengan fixture file Dapodik nyata.
- **Auth hash mismatch:** mitigasi dengan format PBKDF2 kompatibel + test verifikasi.
- **Cookie/session di binding:** mitigasi uji login/logout/reset di dev.

## Verification (definisi selesai migrasi)
- Semua endpoint di atas lulus uji manual (login/daftar/reset, lookup NPSN, import, input nilai, catatan, print).
- `cargo test` (logic) lulus; frontend `npm run build` lulus.
- Tidak ada secret di repo; backup lokal sebelum push/deploy.

## Builder Notes (left to implementation plan)
- Pilihan crate HTTP router (`axum` via workers-rs adapter atau router ringan) — tentukan saat implementasi.
- Struktur modul SQL query.
- Mekanisme service binding Pages→Worker yang paling sederhana untuk repo ini.
