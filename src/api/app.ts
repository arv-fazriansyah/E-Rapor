/// <reference types="@cloudflare/workers-types" />
import { Hono } from 'hono'

export type Env = {
  DB: D1Database
  LICENSE_CODES?: string
}

export const app = new Hono<{ Bindings: Env }>()

app.get('/api/health', (c) => c.json({ ok: true }))
