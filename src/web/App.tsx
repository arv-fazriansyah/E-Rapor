import { useEffect, useState } from 'react'
import { getMe, type SessionUser } from './api'
import { AuthPage } from './AuthPage'
import { RaporDashboard } from './RaporDashboard'

/**
 * App shell (template):
 * - Handles session bootstrap (/api/me)
 * - Shows AuthPage when unauthenticated
 * - Renders dashboard module when authenticated
 *
 * To reuse for another app on the same domain, replace RaporDashboard with your dashboard module.
 */
export default function App() {
  const [user, setUser] = useState<SessionUser | null>(null)
  const [school, setSchool] = useState<any>(null)
  const [checked, setChecked] = useState(false)

  async function refresh() {
    try {
      const me: any = await getMe()
      setUser(me.user || null)
      setSchool(me.school || null)
    } catch {
      setUser(null)
      setSchool(null)
    } finally {
      setChecked(true)
    }
  }

  useEffect(() => { refresh() }, [])

  if (!checked) return <main style={{ minHeight: '100vh', background: '#fafafa' }} />
  if (!user) return <AuthPage onDone={refresh} />

  return (
    <RaporDashboard
      initialUser={user}
      initialSchool={school}
      onLogout={async () => { setUser(null); setSchool(null) }}
    />
  )
}
