export type SessionUser = { id: string; schoolId: string; role: 'admin' | 'teacher'; name: string; email: string; classId?: string }

export async function api(path: string, opts: RequestInit = {}) {
  const res = await fetch(path, { headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) }, credentials: 'include', ...opts })
  const data = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error((data as any).error || 'Error')
  return data
}

export async function getMe() {
  return api('/api/me') as Promise<{ user: SessionUser | null; school: any; class?: any }>
}
