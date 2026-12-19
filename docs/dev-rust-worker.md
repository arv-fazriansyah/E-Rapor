# Dev - Rust Worker API

Backend default sekarang: Rust Worker (`workers/rapor-api-rust/`) yang diexpose sebagai `/api/*` (kontrak sama dengan TS lama).

## Prasyarat
- Rust toolchain + target wasm: `rustup target add wasm32-unknown-unknown`
- `worker-build`: `cargo install worker-build --locked`
- Node deps: `npm install`

## Jalankan lokal (same-origin via Vite proxy)
1. Jalankan API Rust (port 8790):
   - `npm run dev:api`
   - (langsung: `npx wrangler dev --config workers/rapor-api-rust/wrangler.toml --port 8790 --ip 127.0.0.1`)
2. Jalankan frontend:
   - `npm run dev`
3. Buka `http://127.0.0.1:5173` (proxy `/api` -> `127.0.0.1:8790`).

## Fallback TS (legacy)
- `npm run dev:api:ts` (wrangler pages dev, fungsi TS lama).

## Catatan
- Sebelum start/restart wrangler: cek proses wrangler/workerd yang sedang jalan, matikan hanya proses wrangler yang bentrok (jangan matikan 9router/Node lain), pastikan hanya 1 instance.
- D1 binding: `DB` (migrasi: `drizzle/migrations`).
- Jangan push/deploy tanpa persetujuan user.
