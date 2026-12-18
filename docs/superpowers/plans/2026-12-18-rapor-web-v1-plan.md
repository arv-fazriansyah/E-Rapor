# Rapor Web v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bangun web app rapor v1 (polosan browser) yang bisa dipakai Admin Sekolah & Guru untuk alur inti: setup sekolah/kelas, import siswa Dapodik, mapel+TP, input nilai dengan deskripsi otomatis, dan cetak print view rapor/rekap.

**Architecture:** Satu project Cloudflare Pages (full-stack). Frontend React+Vite (SPA) dengan form HTML polosan; backend API di Cloudflare Pages Functions (Hono) + D1 (SQLite) via Drizzle ORM. Auth session cookie (email+password, hash scrypt). Cetak memakai halaman HTML A4 + CSS `@media print` (tanpa PDF server-side).

**Tech Stack:** TypeScript, Vite, React 18, Hono, Cloudflare Pages Functions, D1, Drizzle ORM + drizzle-kit, bcrypt/scrypt (WebCrypto), Vitest.

**Spec:** `docs/superpowers/specs/2026-12-18-rapor-web-design.md`

## Global Constraints

- UI v1 polosan bawaan browser (tanpa library CSS/component/desain custom). Fokus fungsi.
- Deploy target: Cloudflare free tier (Pages+Functions, D1, R2 opsional nanti, domain `*.pages.dev`). Jangan tambah layanan berbayar.
- Cetak = HTML print view (`@media print`, A4) + `window.print()`/Save as PDF browser.
- 1 sekolah = 1 workspace; data terisolasi per `school_id`. Semua query data wajib filter `school_id`.
- 2 peran: `admin` (Admin Sekolah) dan `teacher` (Guru). Guru hanya akses kelas yang diklaim.
- KKM satu nilai untuk semua mapel (per kelas/semester setting).
- TP: draft dari dataset CP/ATP (seed) + guru bisa pilih/aktifkan/tambah/edit manual.
- Naik kelas hanya semester Genap. Cover hanya Kelas 1.
- Deskripsi nilai: predikat baik/cukup/perlu bimbingan berdasar KKM (pola spreadsheet) + TP terpilih; editable.
- Kokurikuler: 8 dimensi Profil Lulusan fixed, level `Berkembang|Cakap|Mahir`, deskripsi auto draft.
- Jangan commit secrets; jangan deploy/push tanpa persetujuan user.

## Review Focus

- Isolasi tenant: request guru/admin dari sekolah A tidak boleh membaca/menulis data sekolah B (uji dengan 2 school_id).
- Import Dapodik: file dengan header baris 5/data baris 8 (format `daftar_pd-*.xlsx`) ter-parse; file dengan header salah ditolak dengan pesan jelas (bukan crash).
- Nilai kosong: tidak menghasilkan NaN/rank rusak; tampil "Belum input nilai" pada deskripsi/cetak.
- Semester Ganjil: field/keputusan "naik kelas" tidak tampil dan tidak ikut cetak.
- Kelas bukan I: menu/tombol cetak cover tidak tampil.
- Print view A4: rapor tidak melebihi 2 halaman saat print (konten panjang terpotong rapi/paginasi tabel).

## Phase Scope (v1 in this plan)

**In v1:** project scaffold+deploy-local, schema+auth, onboarding sekolah+lisensi kode, upload Dapodik+rombel+token kelas, klaim kelas guru, mapel+KKM, TP (seed manual dataset Fase C minimal + CRUD/pilih), siswa+absen, nilai+deskripsi+jumlah+rank, catatan guru auto, rapor print view, rekap nilai print view.
**Phase 2 (next plan):** kokurikuler UI penuh, sertifikat template editor+generate, cover kelas 1, daftar penyerahan PDF, upload R2 (logo/ttd/cap), hardening lisensi/rotasi token.

## File Structure (target)

- `package.json`, `wrangler.toml`, `vite.config.ts`, `tsconfig.json`, `drizzle.config.ts` — config.
- `functions/api/[[path]].ts` — Pages Function entry; mount Hono app.
- `src/api/app.ts` — Hono app, route mounting, auth middleware.
- `src/api/routes/auth.ts` — register/login/logout/me.
- `src/api/routes/school.ts` — school onboarding, license, school year/semester settings.
- `src/api/routes/classes.ts` — class/rombel, token, claim.
- `src/api/routes/students.ts` — Dapodik import, list/update.
- `src/api/routes/subjects.ts` — mapel aktif + KKM.
- `src/api/routes/tps.ts` — TP list/select/create/update.
- `src/api/routes/grades.ts` — nilai, hitung deskripsi/rank.
- `src/api/routes/reports.ts` — data cetak rapor/rekap.
- `src/db/schema.ts` — Drizzle schema (D1/SQLite).
- `src/db/index.ts` — db binding helper.
- `src/lib/auth.ts` — password hash/verify, session token.
- `src/lib/grade.ts` — pure logic: predikat, deskripsi, total, rank.
- `src/lib/dapodik.ts` — pure parser untuk XLSX Dapodik.
- `src/lib/tp-seed-fase-c.ts` — seed TP Fase C (minimal mapel inti) dengan sumber/versi.
- `src/web/*` — React SPA (pages/components), plain HTML elements.
- `src/web/pages/PrintRapor.tsx`, `PrintRekap.tsx` — print views A4.
- `tests/*.test.ts` — Vitest unit tests (logic murni).

---

### Task 1: Scaffold Project (Cloudflare Pages + Vite React + Hono)

**Files:**
- Create: `package.json`, `wrangler.toml`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/web/main.tsx`, `src/web/App.tsx`, `functions/api/[[path]].ts`, `src/api/app.ts`

**Interfaces:**
- Produces: `GET /api/health` => `{ ok: true }`; SPA served at `/`.

- [ ] **Step 1: Init project files**
  Run in `C:\Users\Fazriansyah\Project-AI\rapor-web`:
  ```powershell
  npm create vite@latest . -- --template react-ts
  npm install hono
  npm install -D wrangler @cloudflare/workers-types
  ```
  (Jika folder tidak kosong, buat scaffold di folder lalu pastikan file Vite ada; jangan timpa doc spec/plan.)

- [ ] **Step 2: Add Hono API entry**
  Create `src/api/app.ts`:
  ```ts
  import { Hono } from 'hono'
  export type Env = { DB: D1Database }
  export const app = new Hono<{ Bindings: Env }>()
  app.get('/api/health', (c) => c.json({ ok: true }))
  ```
  Create `functions/api/[[path]].ts`:
  ```ts
  import { handle } from 'hono/cloudflare-pages'
  import { app } from '../../src/api/app'
  export const onRequest = handle(app)
  ```

- [ ] **Step 3: Configure wrangler D1 binding**
  `wrangler.toml`:
  ```toml
  name = "rapor-web"
  compatibility_date = "2026-12-01"
  pages_build_output_dir = "dist"
  [[d1_databases]]
  binding = "DB"
  database_name = "rapor-web-db"
  database_id = "local-dev"
  ```

- [ ] **Step 4: Run locally**
  Run: `npx wrangler pages dev --proxy 5173 -- npm run dev` (atau `npm run build && npx wrangler pages dev dist`).
  Expected: `/api/health` returns `{"ok":true}`.

- [ ] **Step 5: Commit**
  ```powershell
  git init; git add .; git commit -m "chore: scaffold cloudflare pages vite hono app"
  ```

### Task 2: Database Schema (Drizzle + D1)

**Files:**
- Create: `src/db/schema.ts`, `src/db/index.ts`, `drizzle.config.ts`, `drizzle/migrations/*`
- Modify: `package.json` scripts

**Interfaces:**
- Produces: tables `schools, users, sessions, school_years, classes, class_teachers, students, class_students, subjects, class_subjects, tps, class_tps, grades, grade_descriptions, report_notes, extracurriculars, attendance`. All tenant tables include `school_id`.

- [ ] **Step 1: Install Drizzle**
  Run: `npm install drizzle-orm` and `npm install -D drizzle-kit`

- [ ] **Step 2: Define schema**
  In `src/db/schema.ts` define SQLite tables (integer pk, text ids/uuids as needed). Key columns:
  - `schools(id,name,npsn,email,address,village,district,regency,principal_name,principal_nip,license_code,status,created_at)`
  - `users(id,school_id,role['admin'|'teacher'],name,email,password_hash,nip,created_at)`
  - `sessions(id,user_id,expires_at)`
  - `school_years(id,school_id,label,active)`; `semesters(id,school_year_id,name['Ganjil'|'Genap'],report_date)`
  - `classes(id,school_id,school_year_id,rombel,grade_level,phase,token)`
  - `class_teachers(id,class_id,user_id,is_homeroom)`
  - `students(id,school_id,nis,nipd_nisn_name fields: nisn,name,nickname,gender,birth_place,birth_date,religion,address,rt,rw,hamlet,village,district,parent_father,parent_mother,father_job,mother_job,rombel_source)`
  - `class_students(id,class_id,student_id,absent_s,absent_i,absent_a,previous_education)`
  - `subjects(id,school_id,name,group_name,is_default)`; `class_subjects(id,class_id,subject_id,kkm,active,sort_order)`
  - `tps(id,school_id,subject_id,phase,grade,cp_source,version,text,active_default)`; `class_tps(id,class_id,tp_id,active,custom_text,sort_order)`
  - `grades(id,class_student_id,class_subject_id,semester_id,score)` unique on (class_student,class_subject,semester)
  - `report_notes(id,class_student_id,semester_id,teacher_note,promotion_status)`

- [ ] **Step 3: Generate migration**
  Run: `npx drizzle-kit generate`
  Expected: SQL migration in `drizzle/migrations`.

- [ ] **Step 4: Apply migration locally**
  Run: `npx wrangler d1 migrations apply rapor-web-db --local`
  Expected: tables created.

- [ ] **Step 5: Commit**
  ```powershell
  git add .; git commit -m "feat: add d1 drizzle schema"
  ```

### Task 3: Pure Logic — Grade Calculation (TDD)

**Files:**
- Create: `src/lib/grade.ts`, `tests/grade.test.ts`
- Modify: `package.json` (vitest)

**Interfaces:**
- Produces: `predicate(score:number|null, kkm:number): 'baik'|'cukup'|'perlu_bimbingan'|'belum'`
- Produces: `buildDescription(score:number|null, kkm:number, tps:{high:string;low:string}): string`
- Produces: `calcTotalRank(rows:{studentId:string;scores:(number|null)[]}[]): Map<string,{total:number;rank:number}>`

- [ ] **Step 1: Install vitest**
  Run: `npm install -D vitest`

- [ ] **Step 2: Write failing tests** in `tests/grade.test.ts`
  ```ts
  import { describe, it, expect } from 'vitest'
  import { predicate, buildDescription, calcTotalRank } from '../src/lib/grade'
  describe('predicate', () => {
    it('returns belum for null', () => expect(predicate(null,60)).toBe('belum'))
    it('returns baik when >= kkm + interval', () => expect(predicate(85,60)).toBe('baik'))
    it('returns cukup when >= kkm', () => expect(predicate(65,60)).toBe('cukup'))
    it('returns perlu_bimbingan when < kkm', () => expect(predicate(55,60)).toBe('perlu_bimbingan'))
  })
  it('rank ties share rank', () => {
    const r = calcTotalRank([
      {studentId:'a',scores:[80,80]}, {studentId:'b',scores:[90,90]}, {studentId:'c',scores:[80,80]}
    ])
    expect(r.get('b')?.rank).toBe(1)
    expect(r.get('a')?.rank).toBe(2)
    expect(r.get('c')?.rank).toBe(2)
  })
  ```

- [ ] **Step 3: Run to verify fail**
  Run: `npx vitest run tests/grade.test.ts`
  Expected: FAIL (module missing).

- [ ] **Step 4: Implement minimal `src/lib/grade.ts`**
  - `interval = Math.round((100-kkm)/3)`; baik if `score >= kkm+interval*2?` / follow spreadsheet thresholds (`Q4=100-Q3`, `Q5=kkm+Q3`, `Q6=kkm`) — implement with exact constants from spec note and document in code.
  - `buildDescription` returns `"Belum input nilai!"` for null; else `"menunjukkan penguasaan yang baik dalam {high}, serta perlu peningkatan dalam {low}."` style string (editable later).
  - `calcTotalRank`: sum non-null as 0? (decide: null counts as 0 but flagged) then dense rank by total desc.

- [ ] **Step 5: Run tests pass**
  Run: `npx vitest run tests/grade.test.ts`
  Expected: PASS.

- [ ] **Step 6: Commit**
  ```powershell
  git add src/lib/grade.ts tests/grade.test.ts package.json; git commit -m "feat: add grade predicate description and ranking logic"
  ```

### Task 4: Dapodik XLSX Parser (TDD)

**Files:**
- Create: `src/lib/dapodik.ts`, `tests/dapodik.test.ts`
- Install: `xlsx` (SheetJS) or `exceljs` (pick one; prefer `xlsx` for read)

**Interfaces:**
- Produces: `parseDapodik(buffer:ArrayBuffer): { schoolName?:string; rows: DapodikRow[]; rombels:string[] }`
- Produces: `DapodikRow` with fields: nama,nipd,nisn,jk,tempatLahir,tanggalLahir,agama,alamat,rt,rw,dusun,kelurahan,kecamatan,namaAyah,namaIbu,pekerjaanAyah,pekerjaanIbu,rombel.
- Throws: `Error('FORMAT_DAPODIK_TIDAK_DIKENAL')` when required headers missing.

- [ ] **Step 1: Write failing tests** using a small fixture built in test (create workbook via library) with headers at row 5 and data at row 8 including `Nama,NIPD,NISN,JK,Tempat Lahir,Tanggal Lahir,Rombel Saat Ini`.

- [ ] **Step 2: Run fail** `npx vitest run tests/dapodik.test.ts`

- [ ] **Step 3: Implement parser**
  - Read first sheet; find header row containing `Nama` and `NIPD` and `Rombel Saat Ini`.
  - Map columns by header name (not fixed index). Handle merged parent headers by reading subheader row (row after header) for Ayah/Ibu Nama/Pekerjaan.
  - Normalize JK `L/P`, date to ISO string.

- [ ] **Step 4: Run pass**

- [ ] **Step 5: Commit**
  ```powershell
  git add src/lib/dapodik.ts tests/dapodik.test.ts package.json; git commit -m "feat: add dapodik xlsx parser"
  ```

### Task 5: Auth + License + Onboarding (Admin)

**Files:**
- Create: `src/lib/auth.ts`, `src/api/routes/auth.ts`, `src/api/routes/school.ts`, `src/web/pages/Login.tsx`, `src/web/pages/RegisterAdmin.tsx`, `src/web/pages/OnboardingSchool.tsx`
- Modify: `src/api/app.ts`, `src/web/App.tsx`

**Interfaces:**
- Produces: `POST /api/auth/register-admin` `{name,email,password,license_code}` => creates school+admin+session.
- Produces: `POST /api/auth/login` `{email,password}` => session cookie.
- Produces: `GET /api/me` => user+school.
- Produces: `PUT /api/school` admin-only => update identitas sekolah.

- [ ] **Step 1: Implement password hash/verify** (`src/lib/auth.ts`) using WebCrypto PBKDF2/SHA-256 (works in Workers) with random salt; `createSession`, `getSessionUser`.
- [ ] **Step 2: Implement routes** with school_id isolation; license code: for v1 use env `LICENSE_CODES` (comma-separated) or table seed — simplest: env var, documented.
- [ ] **Step 3: Build plain forms** (Login/Register/Onboarding) — native `<form>`, `<label>`, `<input>`.
- [ ] **Step 4: Manual verify**
  Run local dev; register admin with valid license; complete onboarding; reload `/api/me`.
  Expected: session persists, school saved.
- [ ] **Step 5: Commit**
  ```powershell
  git add .; git commit -m "feat: add admin auth license and school onboarding"
  ```

### Task 6: School Year, Rombel (from Import), Class Token, Teacher Claim

**Files:**
- Create: `src/api/routes/classes.ts`, `src/web/pages/AdminClasses.tsx`, `src/web/pages/TeacherJoinClass.tsx`
- Modify: routes/app

**Interfaces:**
- Produces: `POST /api/school-years` admin.
- Produces: `POST /api/import/students` admin multipart XLSX + `school_year_id` => imports students, creates classes per distinct rombel, generates token per class.
- Produces: `GET /api/classes` (admin: all in school; teacher: claimed).
- Produces: `POST /api/classes/:id/claim` teacher `{token}` => creates class_teachers.
- Produces: `PUT /api/classes/:id/homeroom` teacher => set wali kelas name/nip (stored on user/class_teacher).

- [ ] **Step 1: Implement import endpoint** using `parseDapodik`; upsert students by (school_id, nisn or nipd); create school_year classes for each rombel.
- [ ] **Step 2: Implement token claim**; token compared constant-time; one claim binds teacher.
- [ ] **Step 3: Plain UI** admin upload + list classes/tokens; teacher join form.
- [ ] **Step 4: Verify** import sample Dapodik file; see rombels+tokens; teacher claims.
- [ ] **Step 5: Commit**

### Task 7: Subjects + KKM + TP

**Files:**
- Create: `src/api/routes/subjects.ts`, `src/api/routes/tps.ts`, `src/lib/tp-seed-fase-c.ts`, `src/web/pages/Subjects.tsx`, `src/web/pages/TpManager.tsx`

**Interfaces:**
- Produces: `GET/PUT /api/classes/:id/subjects` (active mapel + single KKM value stored per class setting).
- Produces: `GET /api/tps?phase=C&subject=...` returns seeded + custom TP.
- Produces: `POST/PUT /api/classes/:id/tps` select/activate/add/edit manual TP.

- [ ] **Step 1: Seed minimal TP dataset** for Fase C mapel inti (PAIBP,PKn,B.IND,MTK,IPAS,PJOK,B.ING,SENI RUPA,KKA,B.SUN,PLH) as structured array with `cp_source:'Kepka BSKAP 046/H/KR/2025', version:'2025'`; mark editable.
- [ ] **Step 2: Subject defaults per fase** (Fase C list) auto-created when class grade selected.
- [ ] **Step 3: UI** checklist mapel aktif, KKM input (one number), TP checklist + add manual.
- [ ] **Step 4: Verify** class V gets Fase C default subjects/TP.
- [ ] **Step 5: Commit**

### Task 8: Grades + Auto Description + Rank + Notes

**Files:**
- Create: `src/api/routes/grades.ts`, `src/web/pages/Grades.tsx`, `src/web/pages/Notes.tsx`
- Modify: uses `src/lib/grade.ts`

**Interfaces:**
- Produces: `GET /api/classes/:id/grades?semester=` matrix students x active subjects.
- Produces: `PUT /api/grades` upsert score.
- Produces: `GET /api/classes/:id/report-data?semester=` returns computed total/rank/descriptions/notes.

- [ ] **Step 1: Grades API** upsert + compute descriptions using selected class TPs (high/low TP picked by score rank within subject or by order) and `buildDescription`.
- [ ] **Step 2: Rank/total** computed server-side via `calcTotalRank`.
- [ ] **Step 3: Notes** endpoint; auto-generate draft from report-data (strongest/weakest subject, attendance, rank); promotion_status only when semester Genap.
- [ ] **Step 4: UI** grade grid (table input), notes editor with "Generate" button.
- [ ] **Step 5: Verify** with sample 23 students; totals/rank match spreadsheet logic spot-check.
- [ ] **Step 6: Commit**

### Task 9: Print Views (Rapor + Rekap Nilai)

**Files:**
- Create: `src/web/pages/PrintRapor.tsx`, `src/web/pages/PrintRekap.tsx`, `src/web/print.css`
- Modify: routes/report endpoints

**Interfaces:**
- Produces: `/print/rapor/:classId/:studentId?semester=` printable A4 (max 2 halaman).
- Produces: `/print/rekap/:classId?semester=` printable A4 landscape/portrait table.
- Produces: print button calls `window.print()`.

- [ ] **Step 1: Build rapor HTML** matching mapped fields (identitas, tabel mapel nilai+deskripsi, kokurikuler text block placeholder, ekskul, catatan, ketidakhadiran, tanda tangan, keputusan naik kelas only Genap).
- [ ] **Step 2: Add `@media print` CSS** A4, margins, page-break rules, hide nav/buttons.
- [ ] **Step 3: Build rekap nilai table** students x subjects + total + rank.
- [ ] **Step 4: Manual verify** browser print preview shows rapor <= 2 pages; rekap readable.
- [ ] **Step 5: Commit**

### Task 10: Smoke Test + Local Run README

**Files:**
- Create: `README.md`
- Modify: `package.json` scripts

**Interfaces:**
- Produces: scripts `dev`, `build`, `test`, `db:migrate:local`.

- [ ] **Step 1: Add scripts** and README (setup, migrate, dev, akun admin pertama, import Dapodik).
- [ ] **Step 2: Run all tests**
  Run: `npm run test`
  Expected: PASS.
- [ ] **Step 3: Run build**
  Run: `npm run build`
  Expected: build succeeds.
- [ ] **Step 4: Commit**
  ```powershell
  git add .; git commit -m "docs: add local run instructions"
  ```

## Self-Review Notes

- Spec coverage: alur 1-5,7,8(nilai/catatan/TP) dan cetak rapor+rekap tercakup. Phase 2 eksplisit untuk kokurikuler penuh UI, sertifikat editor, cover, penyerahan, R2.
- Isolasi tenant disebut di Global Constraints + Review Focus; setiap route harus ambil `school_id` dari session (bukan dari body).
- Deskripsi/rank logic diuji (Task 3). Parser Dapodik diuji (Task 4).
- Print A4 max 2 halaman diverifikasi manual (Task 9).
- Tidak ada deploy/push; Cloudflare free tier only. 

## Execution Handoff

Plan saved. Implementasi mengikuti skill eksekusi yang dipilih user.