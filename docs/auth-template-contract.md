# Auth Template Contract (Same Domain)

Project ini dipisah menjadi 2 bagian:

- **Auth Shell (template, reusable):** `src/web/App.tsx` + `src/web/AuthPage.tsx` + `src/web/api.ts`
- **Dashboard Module (swappable):** `src/web/RaporDashboard.tsx`

Untuk memakai dashboard aplikasi lain pada domain yang sama:
1. Pertahankan `App.tsx`, `AuthPage.tsx`, `api.ts`.
2. Ganti import/render `RaporDashboard` di `App.tsx` dengan dashboard modul kamu.
3. Dashboard modul menerima props: `initialUser`, `initialSchool`, `onLogout()`.

## Kontrak Auth API (same-origin `/api`)

- Sesi memakai cookie HttpOnly `sid` (same domain).
- `GET /api/me` -> `200 { user, school, class }` atau `401 { user: null }` bila belum login.
- `POST /api/auth/register-admin` body: `{ npsn, password, licenseCode, ... }` -> set cookie `sid`.
- `POST /api/auth/login` body: `{ npsn, password }` -> set cookie `sid`.
- `POST /api/auth/reset-password` body: `{ npsn, licenseCode, newPassword }`.
- `POST /api/auth/class-login` body: `{ token }` -> set cookie `sid` (sesi kelas).
- `POST /api/auth/logout` -> hapus cookie `sid`.
- Error format: `{ "error": "..." }` dengan status code sesuai.

## Catatan
- Karena same-domain, tidak perlu CORS khusus.
- Dashboard terpisah cukup bergantung pada kontrak `/api/me` + endpoint auth di atas.
