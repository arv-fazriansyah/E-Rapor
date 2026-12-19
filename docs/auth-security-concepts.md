# Konsep Auth/Security (untuk template auth + Rust Worker)

Catatan konsep (referensi: pola better-auth, diimplementasikan native di Rust Worker).

## Prinsip
- Backend adalah sumber kebenaran keamanan; frontend hanya UX.
- Kontrak auth dipisah dari modul dashboard (dashboard bisa diganti).

## Konsep yang diterapkan
- **Sesi server-side**: session id acak, disimpan di D1 (`sessions`), ada expiry, dihapus saat logout/reset.
- **Cookie aman**: `sid` HttpOnly; `SameSite` ketat; `Secure` saat HTTPS; path jelas.
- **Password**: hash kuat (PBKDF2/Argon2id), verifikasi aman; jangan simpan/plaintext.
- **RBAC/ownership**: role `admin` dan sesi `kelas/guru`; setiap endpoint cek scope `school_id`/`class_id`.
- **Kontrak stabil**: `GET /api/me`, login/register/reset/class-login/logout, format error `{ "error": "..." }`.
- **Validasi input**: NPSN, kode lisensi, password, enum status, ukuran/tipe file import XLSX.
- **Proteksi abuse**: rate limit login/reset/lookup NPSN; pesan error tidak membocorkan data sensitif.
- **Audit seperlunya**: login gagal/reset password (tanpa data sensitif).

## Status di project ini
- Sudah ada dasar: cookie `sid` HttpOnly + sesi D1 + PBKDF2 + cek role/scope dasar.
- Perlu ditingkatkan: rate limit, kebijakan `Secure` cookie produksi, hardening validasi/upload, CSRF policy untuk aksi tulis cookie-based, audit log.
