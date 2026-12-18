export type SessionUser = { id: string; schoolId: string; role: 'admin' | 'teacher'; name: string; email: string }

const enc = (s: string) => new TextEncoder().encode(s)
const hex = (buf: ArrayBuffer) => Array.from(new Uint8Array(buf)).map((b) => b.toString(16).padStart(2, '0')).join('')
const fromHex = (s: string) => new Uint8Array(s.match(/.{1,2}/g)!.map((b) => parseInt(b, 16)))

async function pbkdf2(password: string, salt: Uint8Array) {
  const key = await crypto.subtle.importKey('raw', enc(password), 'PBKDF2', false, ['deriveBits'])
  const bits = await crypto.subtle.deriveBits({ name: 'PBKDF2', salt: salt as BufferSource, iterations: 100000, hash: 'SHA-256' }, key, 256)
  return hex(bits)
}

export async function hashPassword(password: string) {
  const salt = crypto.getRandomValues(new Uint8Array(16))
  const hash = await pbkdf2(password, salt)
  return `pbkdf2:${hex(salt.buffer)}:${hash}`
}

export async function verifyPassword(password: string, stored: string) {
  const [kind, saltHex, hash] = stored.split(':')
  if (kind !== 'pbkdf2') return false
  const actual = await pbkdf2(password, fromHex(saltHex))
  return actual === hash
}

export function newId() {
  return crypto.randomUUID()
}

export function sessionCookie(id: string, maxAgeSec = 60 * 60 * 24 * 7) {
  return `sid=${encodeURIComponent(id)}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${maxAgeSec}`
}

export function clearSessionCookie() {
  return 'sid=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0'
}

export function readSessionId(cookieHeader: string | null | undefined) {
  if (!cookieHeader) return null
  const m = cookieHeader.match(/(?:^|;\s*)sid=([^;]+)/)
  return m ? decodeURIComponent(m[1]) : null
}
