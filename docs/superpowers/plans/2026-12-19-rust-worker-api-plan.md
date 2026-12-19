# Rapor Web - Rust Worker API Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ganti backend TypeScript/Hono (Pages Functions) dengan Rust Cloudflare Worker yang mempertahankan kontrak `/api/*` yang sama, dipakai frontend Pages via service binding/proxy.

**Architecture:** Buat Worker Rust terpisah di `workers/rapor-api-rust/` (workers-rs + D1). Frontend Pages tetap di root; `functions/api/[[path]].ts` meneruskan `/api/*` ke Worker binding. Migrasi bertahap per domain endpoint dengan parity test/manual check.

**Tech Stack:** Rust (stable), workers-rs, worker D1, serde/serde_json, calamine (XLSX), sha2/hmac/pbkdf2 crates (kompatibel format hash), Cloudflare Wrangler.

**Spec:** `docs/superpowers/specs/2026-12-19-rust-worker-api-design.md`

## Global Constraints

- Kontrak API harus kompatibel dengan frontend saat ini (path, method, shape JSON, cookie `sid`, status code utama).
- D1 binding tetap bernama `DB`; gunakan migrasi SQL existing di `drizzle/migrations` (jangan buat schema paralel).
- Password hash harus kompatibel dengan format lama `pbkdf2:<saltHex>:<hashHex>` (PBKDF2-SHA256, 100k iterasi, 32 bytes) agar user lama bisa login.
- Jangan commit/push/deploy/ubah secret; jangan matikan 9router; matikan hanya proses wrangler saat restart.
- Semua endpoint error mengembalikan JSON `{ "error": string }` (kecuali print HTML).
- Waktu pakai ISO string UTC (`new Date().toISOString()` setara) untuk field `*_at`.

## Review Focus

- Login lama (hash PBKDF2 TS) gagal diverifikasi di Rust karena encoding/iterasi/salt berbeda — user tidak bisa login.
- Cookie `sid` tidak terkirim/ter-set dengan atribut yang salah saat lewat Pages proxy/service binding — sesi hilang.
- Import XLSX Dapodik (header row 5, subheader 6, data 7, kolom B/C/E/AQ/Tanggal Unduh) menghasilkan rombel/tahun ajaran salah atau mutasi massal.
- Endpoint yang butuh body JSON tapi frontend kirim field opsional (`npsn`, `licenseCode`) crash/500 karena unwrap.
- Print HTML/encoding karakter Indonesia rusak atau content-type salah sehingga browser download/broken.

---

## File Structure (target)

- Create: `workers/rapor-api-rust/Cargo.toml` — dependensi worker Rust.
- Create: `workers/rapor-api-rust/wrangler.toml` — config worker + D1 binding.
- Create: `workers/rapor-api-rust/src/lib.rs` — entry fetch, router dispatch.
- Create: `workers/rapor-api-rust/src/http.rs` — helper JSON response/error/cookie/parse.
- Create: `workers/rapor-api-rust/src/auth.rs` — PBKDF2 verify/hash, session lookup, guards.
- Create: `workers/rapor-api-rust/src/db.rs` — helper D1 query/row mapping.
- Create: `workers/rapor-api-rust/src/routes/mod.rs` — route table.
- Create: `workers/rapor-api-rust/src/routes/health.rs` — `GET /api/health`.
- Create: `workers/rapor-api-rust/src/routes/auth_routes.rs` — register/login/class-login/reset/logout/me.
- Create: `workers/rapor-api-rust/src/routes/school.rs` — school lookup/update, school years.
- Create: `workers/rapor-api-rust/src/routes/classes.rs` — classes/claim/students/subjects/tps.
- Create: `workers/rapor-api-rust/src/routes/grades_notes.rs` — grades/notes/generate.
- Create: `workers/rapor-api-rust/src/routes/import.rs` — import XLSX Dapodik.
- Create: `workers/rapor-api-rust/src/routes/print.rs` — print rekap/rapor HTML.
- Create: `workers/rapor-api-rust/src/dapodik.rs` — parser XLSX + tahun ajaran.
- Create: `workers/rapor-api-rust/src/grades.rs` — kalkulasi nilai/rank/deskripsi (port dari `src/lib/grades.ts`).
- Create: `workers/rapor-api-rust/src/templates.rs` — HTML print template.
- Modify: `functions/api/[[path]].ts` — forward ke service binding Worker Rust.
- Modify: `wrangler.toml` (root Pages) — tambah service binding ke worker API.
- Modify: `vite.config.ts` — proxy `/api` ke worker Rust dev port.
- Modify: `package.json` — script dev/build untuk worker Rust (tanpa mengganggu script web).
- Keep (referensi parity): `src/api/app.ts`, `src/lib/*.ts`, `src/db/schema.ts`.

---

### Task 1: Scaffold Worker Rust + Health

**Files:**
- Create: `workers/rapor-api-rust/Cargo.toml`
- Create: `workers/rapor-api-rust/wrangler.toml`
- Create: `workers/rapor-api-rust/src/lib.rs`
- Create: `workers/rapor-api-rust/src/http.rs`
- Create: `workers/rapor-api-rust/src/routes/mod.rs`
- Create: `workers/rapor-api-rust/src/routes/health.rs`

**Interfaces:**
- Produces: `GET /api/health` => `200 {"ok":true}`.
- Produces: helper `json_ok<T: Serialize>(T) -> Result<Response>` dan `json_err(msg,&str,status)->Result<Response>`.

- [ ] **Step 1: Tulis test unit kecil untuk helper response**

```rust
#[test]
fn health_body_shape() {
    let body = serde_json::json!({"ok": true});
    assert_eq!(body["ok"], true);
}
```

- [ ] **Step 2: Jalankan test (harus FAIL karena crate belum ada)**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: FAIL (manifest/project not found)

- [ ] **Step 3: Buat scaffold worker-rs minimal**

`Cargo.toml` dependensi minimum: `worker`, `serde`, `serde_json`. `lib.rs` export `#[event(fetch)]` yang route `/api/health` ke JSON `{ok:true}`, selainnya 404 JSON.

- [ ] **Step 4: Jalankan test**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: PASS

- [ ] **Step 5: Smoke lokal worker**

Run: `npx wrangler dev --config workers/rapor-api-rust/wrangler.toml --port 8787 --ip 127.0.0.1`
Expected: `GET http://127.0.0.1:8787/api/health` => `{"ok":true}` (cek lalu hentikan proses wrangler)

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust
git commit -m "feat(api-rust): scaffold worker and health endpoint"
```

### Task 2: D1 helper + Auth/Password + Session

**Files:**
- Create: `workers/rapor-api-rust/src/db.rs`
- Create: `workers/rapor-api-rust/src/auth.rs`
- Modify: `workers/rapor-api-rust/src/lib.rs`
- Test: `workers/rapor-api-rust/src/auth.rs` (unit tests module)

**Interfaces:**
- Consumes: D1 binding `DB`.
- Produces: `hash_password(password:&str)->String` format `pbkdf2:<salt_hex>:<hash_hex>`.
- Produces: `verify_password(password:&str, stored:&str)->bool` kompatibel hash TS.
- Produces: `get_session_user(req, env) -> Option<SessionUser { user_id, school_id, role, class_id, name, email }>` (baca cookie `sid`, join sessions/users).

- [ ] **Step 1: Tulis test hash kompatibel (failing)**

```rust
#[test]
fn pbkdf2_format_and_verify() {
    let h = hash_password("secret123");
    assert!(h.starts_with("pbkdf2:"));
    assert!(verify_password("secret123", &h));
    assert!(!verify_password("wrong", &h));
}
```

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml pbkdf2_format_and_verify -v`
Expected: FAIL

- [ ] **Step 3: Implement PBKDF2-SHA256 (100_000, 32 bytes, salt 16 bytes random) + hex encode**

Pastikan format persis `pbkdf2:<saltHex>:<hashHex>`.

- [ ] **Step 4: Implement db/auth helper**

`db.rs`: fungsi ambil `D1Database` dari env. `auth.rs`: parse cookie `sid`, query session+user, helpers `require_user`, `require_admin`.

- [ ] **Step 5: Jalankan test**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): add d1 helpers and password/session auth"
```

### Task 3: Auth Routes + School Lookup

**Files:**
- Create: `workers/rapor-api-rust/src/routes/auth_routes.rs`
- Create: `workers/rapor-api-rust/src/routes/school.rs`
- Modify: `workers/rapor-api-rust/src/routes/mod.rs`
- Modify: `workers/rapor-api-rust/src/lib.rs`

**Interfaces:**
- Produces endpoints: `POST /api/auth/register-admin`, `POST /api/auth/login`, `POST /api/auth/class-login`, `POST /api/auth/reset-password`, `POST /api/auth/logout`, `GET /api/me`.
- Produces: `GET /api/school-lookup?npsn=&licenseCode=`.
- Produces: `PUT /api/school` (admin only).

- [ ] **Step 1: Tulis test unit untuk validasi input auth (failing)**

Contoh: register tanpa npsn => error `NPSN wajib`; license invalid => `Kode lisensi tidak valid`.

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml auth_ -v`
Expected: FAIL

- [ ] **Step 3: Implement route handlers**

Ikuti perilaku TS: license dicek dulu, lalu NPSN; register set cookie `sid` (HttpOnly, SameSite=Lax, Path=/, Max-Age 7 hari). Login dukung `npsn` (utama) dan fallback `email`. Reset password verifikasi NPSN + license sekolah.

- [ ] **Step 4: Implement school-lookup**

Urutan: jika `licenseCode` ada, validasi dulu; validasi npsn ada; cek NPSN sudah terdaftar di DB (409); fetch `https://api.data.belajar.id/.../details/{npsn}`; map field sama dengan TS.

- [ ] **Step 5: Jalankan tests + smoke wrangler**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: PASS
Smoke: `POST /api/auth/register-admin` dengan body valid di wrangler dev lokal => 200 + Set-Cookie `sid`.

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): port auth and school lookup routes"
```

### Task 4: School Years, Classes, Students, Subjects, TPs

**Files:**
- Create: `workers/rapor-api-rust/src/routes/classes.rs`
- Modify: `workers/rapor-api-rust/src/routes/school.rs`
- Modify: `workers/rapor-api-rust/src/routes/mod.rs`

**Interfaces:**
- Produces: `/api/school-years` (POST/GET/DELETE), `/api/classes` (GET), `/api/classes/:id/claim`.
- Produces: `/api/classes/:id/students` (GET), `/api/class-students/:id/status` (PUT).
- Produces: `/api/classes/:id/subjects` (GET), `/api/classes/:id/subjects/setup` (POST).
- Produces: `/api/classes/:id/tps` (GET/POST seed/POST/PUT class-tps/:id).

- [ ] **Step 1: Tulis test mapping/validasi status (failing)**

Status siswa hanya `aktif|mutasi|keluar|lulus`.

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml class_ -v`
Expected: FAIL

- [ ] **Step 3: Implement school years + delete batch FK-safe**

Delete order setara TS (hapus sessions class, report_notes, grades, class_tps, class_students, class_subjects, class_teachers, classes, semesters, tps, subjects, school_year). Gunakan chunking untuk IN list.

- [ ] **Step 4: Implement classes/students/subjects/tps**

Jaga guard: admin owns school; class session/teacher limited to own class. `setup` subject bersifat idempotent (cek existing subject code/name per school+year). `seed` TP default Fase C (port dari `src/lib/grades.ts`).

- [ ] **Step 5: Jalankan tests**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): port class and subject management routes"
```

### Task 5: Grades, Notes, Calc Logic

**Files:**
- Create: `workers/rapor-api-rust/src/grades.rs`
- Create: `workers/rapor-api-rust/src/routes/grades_notes.rs`
- Modify: `workers/rapor-api-rust/src/routes/mod.rs`

**Interfaces:**
- Produces: pure fns `final_score`, `rank_scores`, `auto_description` (signature Rust setara TS).
- Produces: `/api/classes/:id/grades` GET, `/api/grades` PUT, `/api/classes/:id/notes` GET, `/api/notes` PUT, `/api/classes/:id/notes/generate` POST.

- [ ] **Step 1: Port test kasus dari `tests/grade.test.ts` ke Rust (failing)**

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml grades:: -v`
Expected: FAIL

- [ ] **Step 3: Implement `grades.rs`**

Port `defaultTpSeed`, `finalScore`, `rankScores` (competition ranking 1,2,2,4), `autoDescription`.

- [ ] **Step 4: Implement routes grades/notes**

Upsert grade/note dengan unique key (`class_student_id`,`class_subject_id`,`semester_id`) / (`class_student_id`,`semester_id`). Generate notes memakai avg final score per student.

- [ ] **Step 5: Jalankan tests**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): port grades and notes logic"
```

### Task 6: Import XLSX Dapodik

**Files:**
- Create: `workers/rapor-api-rust/src/dapodik.rs`
- Create: `workers/rapor-api-rust/src/routes/import.rs`
- Modify: `workers/rapor-api-rust/src/routes/mod.rs`
- Test: `workers/rapor-api-rust/src/dapodik.rs`

**Interfaces:**
- Produces: `parse_dapodik_students(bytes:&[u8]) -> Result<ParsedDapodik { rows, class_names, inferred_year_label }>`
- Produces: `POST /api/import/students` (multipart field `file`) perilaku sama: auto-detect tahun ajaran dari `Tanggal Unduh` (fallback sekarang), upsert student, upsert class_student, mark missing as `mutasi`.

- [ ] **Step 1: Tulis test parser dengan fixture XLSX (failing)**

Copy/gunakan `tests/fixtures/dapodik-sample.xlsx` sebagai fixture test (baca bytes). Assert row count, class names, inferred year.

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml dapodik:: -v`
Expected: FAIL

- [ ] **Step 3: Implement parser**

Rule: ambil `Tanggal Unduh` (A1..A6 scan), normalisasi cell (`\r` jadi newline, trim), detect header row berisi `Nama` & (`NIPD`/`NISN`), data mulai setelah subheader (skip baris angka 1..). Map kolom: Nama B, NIPD C, NISN E, Rombel AQ.

- [ ] **Step 4: Implement import route**

Preload students/classes/class_students (hindari N+1). Chunk insert/update agar aman untuk limit D1.

- [ ] **Step 5: Jalankan tests + smoke import**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Smoke: import `tests/fixtures/dapodik-sample.xlsx` ke wrangler dev => JSON `{ok:true,...}`.

- [ ] **Step 6: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): port dapodik xlsx import"
```

### Task 7: Print HTML

**Files:**
- Create: `workers/rapor-api-rust/src/templates.rs`
- Create: `workers/rapor-api-rust/src/routes/print.rs`
- Modify: `workers/rapor-api-rust/src/routes/mod.rs`

**Interfaces:**
- Produces: `GET /api/print/rekap/:classId` (HTML).
- Produces: `GET /api/print/rapor/:classId/:classStudentId` (HTML).
- Content-Type: `text/html; charset=utf-8`.

- [ ] **Step 1: Tulis test render template (failing)**

Assert output mengandung judul, nama sekolah, tabel, dan escape HTML dasar.

- [ ] **Step 2: Jalankan test target**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml templates:: -v`
Expected: FAIL

- [ ] **Step 3: Implement template + route**

Port struktur dari `src/lib/templates.ts` (minimal setara). Escape semua nilai user-derived.

- [ ] **Step 4: Jalankan tests + smoke print**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Smoke: buka endpoint print di wrangler dev => HTML render.

- [ ] **Step 5: Commit**

```bash
git add workers/rapor-api-rust/src
git commit -m "feat(api-rust): port print templates"
```

### Task 8: Wire Pages -> Worker Rust + Dev Scripts

**Files:**
- Modify: `functions/api/[[path]].ts`
- Modify: `wrangler.toml` (root Pages)
- Modify: `vite.config.ts`
- Modify: `package.json`

**Interfaces:**
- Produces: request `/api/*` dari Pages diteruskan ke service binding `API_RUST.fetch(request)`.
- Produces: dev script menjalankan worker Rust + vite/pages dengan proxy ke worker.

- [ ] **Step 1: Tambah config binding**

Root `wrangler.toml` tambah service binding `API_RUST` ke worker `rapor-api-rust`. Worker `wrangler.toml` pastikan nama `rapor-api-rust` dan D1 binding `DB`.

- [ ] **Step 2: Ganti Pages function proxy**

`functions/api/[[path]].ts`:
```ts
export const onRequest: PagesFunction<{ API_RUST: Fetcher }> = (context) =>
  context.env.API_RUST.fetch(context.request)
```

- [ ] **Step 3: Update dev wiring**

`vite.config.ts` proxy `/api` ke port worker Rust dev (pilih 1 port tetap, mis. 8787). Tambah npm scripts: `dev:api-rust` (`wrangler dev --config workers/rapor-api-rust/wrangler.toml ...`) dan `dev:all` (jalankan keduanya; dokumentasikan di README/plan note).

- [ ] **Step 4: Smoke end-to-end lokal**

Run: worker rust dev + vite dev. Verifikasi: login daftar/reset, lookup NPSN, import sample, input nilai, generate catatan, print.
Expected: semua OK lewat `/api` same-origin.

- [ ] **Step 5: Commit**

```bash
git add functions/api/[[path]].ts wrangler.toml vite.config.ts package.json workers/rapor-api-rust/wrangler.toml
git commit -m "feat: route pages api to rust worker"
```

### Task 9: Parity Verification + Cleanup + Handoff

**Files:**
- Modify: `README.md` (atau docs dev singkat) jika ada; jika tidak ada, buat `docs/dev-rust-worker.md`.
- Modify: `AGENTS.md` (catatan dev command Rust worker) jika perlu.

**Interfaces:**
- Produces: dokumen cara run/test/build.

- [ ] **Step 1: Jalankan verifikasi**

Run: `cargo test --manifest-path workers/rapor-api-rust/Cargo.toml`
Run: `npm run build`
Expected: PASS

- [ ] **Step 2: Manual parity checklist**

Cek flow: register (NPSN+license, urutan lisensi dulu), login NPSN, reset password, lookup NPSN, import Dapodik sample, setup mapel/TP, nilai/rank/deskripsi, catatan generate, print rapor/rekap.

- [ ] **Step 3: Cleanup**

Pastikan backend TS lama tidak lagi dipakai oleh Pages function. Tandai `src/api/app.ts` sebagai legacy (atau hapus dalam commit terpisah setelah yakin) — jangan hapus sebelum parity lolos.

- [ ] **Step 4: Commit**

```bash
git add docs/dev-rust-worker.md AGENTS.md
git commit -m "docs: add rust worker dev and verification notes"
```

## Notes for Executor

- Gunakan fixture `tests/fixtures/dapodik-sample.xlsx` untuk parity import.
- Jangan paksa push/deploy. Sebelum push/deploy (kalau nanti diminta) buat backup lokal di luar repo.
- Jika ada konflik perilaku antara frontend dan backend lama, pertahankan perilaku yang sudah dipakai frontend saat ini.
- Setelah Task 8, backend aktif adalah Rust Worker; jangan biarkan dua jalur aktif.
