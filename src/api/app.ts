/// <reference types="@cloudflare/workers-types" />
import { Hono } from 'hono'
import { getCookie, setCookie, deleteCookie } from 'hono/cookie'
import { and, eq, inArray } from 'drizzle-orm'
import { getDb, users, schools, sessions, schoolYears, semesters, classes, classTeachers, students, classStudents, subjects, classSubjects, tps, classTps, grades, reportNotes } from '../db'
import { hashPassword, verifyPassword, newId } from '../lib/auth'
import { parseDapodik, schoolYearLabelFromDate } from '../lib/dapodik'
import { buildDescription, calcTotalRank } from '../lib/grade'

export type Env = { DB: D1Database; LICENSE_CODES?: string }
type AppUser = { id: string; schoolId: string; role: 'admin' | 'teacher'; name: string; email: string; classId?: string }
type Vars = { user: AppUser | null }

export const app = new Hono<{ Bindings: Env; Variables: Vars }>()

app.use('*', async (c, next) => {
  const sid = getCookie(c, 'sid')
  if (!sid) { c.set('user', null); return next() }
  const db = getDb(c.env.DB)
  const rows = await db.select().from(sessions).where(eq(sessions.id, sid)).limit(1)
  const sess = rows[0]
  if (!sess || new Date(sess.expiresAt) < new Date()) { c.set('user', null); return next() }
  if (sess.userId) {
    const urows = await db.select().from(users).where(eq(users.id, sess.userId)).limit(1)
    const u = urows[0]
    c.set('user', u ? { id: u.id, schoolId: u.schoolId, role: u.role as any, name: u.name, email: u.email } : null)
  } else if ((sess as any).classId) {
    const cls = (await db.select().from(classes).where(eq(classes.id, (sess as any).classId)).limit(1))[0]
    c.set('user', cls ? { id: 'class:' + cls.id, schoolId: cls.schoolId, role: 'teacher', name: 'Wali Kelas ' + cls.rombel, email: '', classId: cls.id } : null)
  } else {
    c.set('user', null)
  }
  await next()
})

const needUser = (c: any): AppUser => {
  const u = c.get('user') as AppUser | null
  if (!u) throw new Response('Unauthorized', { status: 401 })
  return u
}
const needAdmin = (c: any) => { const u = needUser(c); if (u.role !== 'admin') throw new Response('Forbidden', { status: 403 }); return u }
const assertClassAccess = (u: AppUser, classId: string) => { if ((u as any).classId && (u as any).classId !== classId) throw new Response('Forbidden', { status: 403 }) }
const phaseOf = (grade: string) => ({ I:'A', II:'A', III:'B', IV:'B', V:'C', VI:'C' } as any)[grade] || 'C'

app.get('/api/health', (c) => c.json({ ok: true }))
app.get('/api/me', async (c) => {
  const user = c.get('user')
  if (!user) return c.json({ user: null }, 401)
  const db = getDb(c.env.DB)
  const school = (await db.select().from(schools).where(eq(schools.id, user.schoolId)).limit(1))[0]
  const cls = (user as any).classId ? (await db.select().from(classes).where(eq(classes.id, (user as any).classId)).limit(1))[0] : null
  return c.json({ user, school, class: cls })
})

app.post('/api/auth/register-admin', async (c) => {
  const body = await c.req.json<any>()
  const codes = (c.env.LICENSE_CODES || 'RAPOR-DEMO-2026').split(',').map((s:string)=>s.trim()).filter(Boolean)
  if (!codes.includes(body.licenseCode)) return c.json({ error: 'Kode lisensi tidak valid' }, 400)
  const db = getDb(c.env.DB)
  const npsn = String(body.npsn || '').trim()
  if (!npsn) return c.json({ error: 'NPSN wajib' }, 400)
  const schoolExists = (await db.select().from(schools).where(eq(schools.npsn, npsn)).limit(1))[0]
  if (schoolExists) return c.json({ error: 'Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' }, 409)
  const now = new Date().toISOString(); const schoolId=newId(); const userId=newId(); const sessionId=newId()
  const email = body.email?.trim() || (npsn.toLowerCase() + '@npsn.local')
  const name = body.name?.trim() || 'Operator'
  await db.insert(schools).values({ id: schoolId, name: body.schoolName || 'Sekolah', npsn, email: body.schoolEmail || null, address: body.address || null, village: body.village || null, district: body.district || null, regency: body.regency || null, licenseCode: body.licenseCode, status: 'active', createdAt: now })
  await db.insert(users).values({ id: userId, schoolId, role: 'admin', name, email, passwordHash: await hashPassword(body.password), nip: body.nip || null, createdAt: now })
  await db.insert(sessions).values({ id: sessionId, userId, expiresAt: new Date(Date.now() + 7 * 86400000).toISOString() })
  setCookie(c, 'sid', sessionId, { path: '/', httpOnly: true, sameSite: 'Lax', maxAge: 7 * 86400 })
  return c.json({ ok: true })
})
app.post('/api/auth/class-login', async (c) => {
  const body = await c.req.json<any>()
  const token = String(body.token || '').trim().toUpperCase()
  if (!token) return c.json({ error: 'Token kelas wajib diisi' }, 400)
  const db = getDb(c.env.DB)
  const cls = (await db.select().from(classes).where(eq(classes.token, token)).limit(1))[0]
  if (!cls) return c.json({ error: 'Token kelas tidak ditemukan. Minta token ke Admin Sekolah.' }, 404)
  const sessionId = newId()
  await db.insert(sessions).values({ id: sessionId, userId: null as any, classId: cls.id, expiresAt: new Date(Date.now() + 30 * 86400000).toISOString() } as any)
  setCookie(c, 'sid', sessionId, { path: '/', httpOnly: true, sameSite: 'Lax', maxAge: 30 * 86400 })
  return c.json({ ok: true, class: { id: cls.id, rombel: cls.rombel, gradeLevel: cls.gradeLevel } })
})
app.post('/api/auth/login', async (c) => {
  const body = await c.req.json<any>()
  const db = getDb(c.env.DB)
  let user: any
  const npsn = String(body.npsn || '').trim()
  if (npsn) {
    const school = (await db.select().from(schools).where(eq(schools.npsn, npsn)).limit(1))[0]
    if (school) user = (await db.select().from(users).where(and(eq(users.schoolId, school.id), eq(users.role, 'admin'))).limit(1))[0]
  } else if (body.email) {
    user = (await db.select().from(users).where(eq(users.email, body.email)).limit(1))[0]
  }
  if (!user || !(await verifyPassword(body.password, user.passwordHash))) return c.json({ error: 'NPSN/password salah' }, 401)
  const sessionId = newId(); await db.insert(sessions).values({ id: sessionId, userId: user.id, expiresAt: new Date(Date.now() + 7 * 86400000).toISOString() })
  setCookie(c, 'sid', sessionId, { path: '/', httpOnly: true, sameSite: 'Lax', maxAge: 7 * 86400 })
  return c.json({ ok: true })
})
app.post('/api/auth/reset-password', async (c) => {
  const body = await c.req.json<any>()
  const npsn = String(body.npsn || '').trim()
  const licenseCode = String(body.licenseCode || '').trim()
  const newPassword = String(body.newPassword || '')
  if (!npsn || !licenseCode || !newPassword) return c.json({ error: 'NPSN, kode lisensi, dan password baru wajib diisi' }, 400)
  const db = getDb(c.env.DB)
  const school = (await db.select().from(schools).where(eq(schools.npsn, npsn)).limit(1))[0]
  if (!school) return c.json({ error: 'NPSN tidak ditemukan' }, 404)
  if (school.licenseCode !== licenseCode) return c.json({ error: 'Kode lisensi tidak valid' }, 400)
  const user = (await db.select().from(users).where(and(eq(users.schoolId, school.id), eq(users.role, 'admin'))).limit(1))[0]
  if (!user) return c.json({ error: 'Akun operator tidak ditemukan' }, 404)
  await db.update(users).set({ passwordHash: await hashPassword(newPassword) }).where(eq(users.id, user.id))
  return c.json({ ok: true })
})
app.post('/api/auth/logout', async (c) => {
  const sid = getCookie(c,'sid'); if (sid) { const db=getDb(c.env.DB); await db.delete(sessions).where(eq(sessions.id,sid)) }
  deleteCookie(c,'sid',{path:'/'}); return c.json({ok:true})
})

app.get('/api/school-lookup', async (c) => {
  const npsn = (c.req.query('npsn') || '').trim()
  const licenseCode = (c.req.query('licenseCode') || '').trim()
  if (licenseCode) {
    const codes = (c.env.LICENSE_CODES || 'RAPOR-DEMO-2026').split(',').map((s:string)=>s.trim()).filter(Boolean)
    if (!codes.includes(licenseCode)) return c.json({ error: 'Kode lisensi tidak valid' }, 400)
  }
  if (!npsn) return c.json({ error: 'NPSN wajib' }, 400)
  const db = getDb(c.env.DB)
  const existing = (await db.select().from(schools).where(eq(schools.npsn, npsn)).limit(1))[0]
  if (existing) return c.json({ error: 'Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' }, 409)
  try {
    const res = await fetch(`https://api.data.belajar.id/data-portal-backend/v1/master-data/satuan-pendidikan/details/${encodeURIComponent(npsn)}`)
    if (!res.ok) return c.json({ error: 'Sekolah tidak terdaftar / NPSN tidak ditemukan' }, 404)
    const data = await res.json() as any
    const s = data?.satuanPendidikan || data?.data?.satuanPendidikan
    if (!s || !s.nama) return c.json({ error: 'Sekolah tidak terdaftar / NPSN tidak ditemukan' }, 404)
    return c.json({
      name: s.nama || '',
      npsn: s.npsn || npsn,
      email: s.email || '',
      address: s.alamatJalan || '',
      village: s.namaDesaDagri || s.namaDesa || '',
      district: s.namaKecamatanDagri || s.namaKecamatan || '',
      regency: s.namaKabupatenDagri || s.namaKabupaten || '',
    })
  } catch (e: any) {
    if (e instanceof Response) throw e
    return c.json({ error: 'Gagal mengambil data sekolah' }, 502)
  }
})

app.put('/api/school', async (c) => {
  const u = needAdmin(c); const body = await c.req.json<any>(); const db=getDb(c.env.DB)
  await db.update(schools).set({ name:body.name, npsn:body.npsn, email:body.email, address:body.address, village:body.village, district:body.district, regency:body.regency, principalName:body.principalName, principalNip:body.principalNip }).where(eq(schools.id, u.schoolId))
  return c.json({ok:true})
})

app.post('/api/school-years', async (c) => {
  const u=needAdmin(c); const body=await c.req.json<any>(); const db=getDb(c.env.DB); const id=newId()
  const label = String(body.label || '').trim()
  if (!label) return c.json({ error: 'Tahun ajaran wajib diisi' }, 400)
  const exists = (await db.select().from(schoolYears).where(and(eq(schoolYears.schoolId, u.schoolId), eq(schoolYears.label, label))).limit(1))[0]
  if (exists) return c.json({ error: 'Tahun ajaran sudah ada' }, 400)
  await db.insert(schoolYears).values({ id, schoolId:u.schoolId, label, active:true })
  for (const name of ['Ganjil','Genap'] as const) await db.insert(semesters).values({ id:newId(), schoolYearId:id, name, reportDate: body[`${name.toLowerCase()}ReportDate`] || null })
  return c.json({ok:true,id})
})
app.get('/api/school-years', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB)
  const years = await db.select().from(schoolYears).where(eq(schoolYears.schoolId,u.schoolId))
  const sems = years.length ? await db.select().from(semesters).where(inArray(semesters.schoolYearId, years.map(y=>y.id))) : []
  return c.json({years, semesters:sems})
})

async function batchDeleteByIds(db:any, table:any, col:any, ids:string[]) {
  if (!ids.length) return
  const stmts:any[] = []
  for (let i = 0; i < ids.length; i += 80) stmts.push(db.delete(table).where(inArray(col, ids.slice(i, i + 80))))
  if (stmts.length === 1) { await stmts[0]; return }
  await db.batch(stmts)
}

app.delete('/api/school-years/:id', async (c) => {
  const u=needAdmin(c); const db=getDb(c.env.DB); const id=c.req.param('id')
  const sy=(await db.select().from(schoolYears).where(and(eq(schoolYears.id,id), eq(schoolYears.schoolId,u.schoolId))).limit(1))[0]
  if(!sy) return c.json({error:'Tahun ajaran tidak ditemukan'},404)
  const cls = await db.select().from(classes).where(and(eq(classes.schoolYearId,id), eq(classes.schoolId,u.schoolId)))
  const classIds = cls.map(x=>x.id)
  const sems = await db.select().from(semesters).where(eq(semesters.schoolYearId,id))
  const semIds = sems.map(x=>x.id)
  if (classIds.length) {
    const csRows = await db.select().from(classStudents).where(inArray(classStudents.classId, classIds))
    const csIds = csRows.map((x:any)=>x.id)
    await batchDeleteByIds(db, reportNotes, reportNotes.classStudentId, csIds)
    await batchDeleteByIds(db, grades, grades.classStudentId, csIds)
    await batchDeleteByIds(db, classTps, classTps.classId, classIds)
    await batchDeleteByIds(db, classSubjects, classSubjects.classId, classIds)
    await batchDeleteByIds(db, classTeachers, classTeachers.classId, classIds)
    await batchDeleteByIds(db, classStudents, classStudents.classId, classIds)
    await batchDeleteByIds(db, sessions, sessions.classId, classIds)
    await batchDeleteByIds(db, classes, classes.id, classIds)
  }
  await batchDeleteByIds(db, semesters, semesters.id, semIds)
  // detach/delete students that belong to this school year
  await db.delete(students).where(and(eq(students.schoolId, u.schoolId), eq(students.schoolYearId, id)))
  await db.delete(schoolYears).where(eq(schoolYears.id,id))
  return c.json({ok:true})
})

app.post('/api/import/students', async (c) => {
  const u=needAdmin(c); const db=getDb(c.env.DB)
  const form = await c.req.formData()
  const file = form.get('file') as File | null
  let schoolYearId = String(form.get('schoolYearId')||'')
  if (!file) return c.json({error:'File wajib'},400)
  const buf = await file.arrayBuffer()
  let parsed; try { parsed = parseDapodik(buf) } catch(e:any) { return c.json({error: e.message||'Format tidak dikenal'},400) }
  // auto-detect/create school year when not provided
  let sy: any = null
  if (schoolYearId) {
    sy = (await db.select().from(schoolYears).where(and(eq(schoolYears.id,schoolYearId), eq(schoolYears.schoolId,u.schoolId))).limit(1))[0]
    if (!sy) return c.json({error:'Tahun ajaran tidak ditemukan'},400)
  } else {
    const label = schoolYearLabelFromDate(parsed.downloadedAt)
    sy = (await db.select().from(schoolYears).where(and(eq(schoolYears.schoolId,u.schoolId), eq(schoolYears.label, label))).limit(1))[0]
    if (!sy) {
      const id = newId()
      await db.insert(schoolYears).values({ id, schoolId: u.schoolId, label, active:true })
      for (const name of ['Ganjil','Genap'] as const) {
        await db.insert(semesters).values({ id: newId(), schoolYearId: id, name, reportDate: null })
      }
      sy = { id, schoolId: u.schoolId, label }
    }
    schoolYearId = sy.id
  }
  // create classes per rombel (preload existing)
  const existingClasses = await db.select().from(classes).where(and(eq(classes.schoolId,u.schoolId), eq(classes.schoolYearId,schoolYearId)))
  const rombelMap = new Map<string,string>(existingClasses.map((x:any)=>[x.rombel, x.id]))
  for (const r of parsed.rombels) {
    if (rombelMap.has(r)) continue
    const gradeLevel = (r.match(/Kelas\s+(\d+|I|II|III|IV|V|VI)/i)?.[1] || 'V').toUpperCase()
    const gradeRoman = ({'1':'I','2':'II','3':'III','4':'IV','5':'V','6':'VI'} as any)[gradeLevel] || gradeLevel
    const id=newId(); rombelMap.set(r,id)
    await db.insert(classes).values({ id, schoolId:u.schoolId, schoolYearId, rombel:r, gradeLevel:gradeRoman, phase:phaseOf(gradeRoman), token: Math.random().toString(36).slice(2,8).toUpperCase() })
  }

  // preload students + class links for fast upsert
  const allStudents = await db.select().from(students).where(eq(students.schoolId,u.schoolId))
  const byNisn = new Map<string, any>()
  const byNis = new Map<string, any>()
  for (const s of allStudents as any[]) { if (s.nisn) byNisn.set(s.nisn, s); if (s.nis) byNis.set(s.nis, s) }
  const yearClassIds = Array.from(rombelMap.values())
  const allLinks = yearClassIds.length ? await db.select().from(classStudents).where(inArray(classStudents.classId, yearClassIds)) : []
  const linkByClassStudent = new Map<string, any>() // key: classId::studentId
  const linksByStudent = new Map<string, any[]>()
  for (const l of allLinks as any[]) {
    linkByClassStudent.set(l.classId + '::' + l.studentId, l)
    const arr = linksByStudent.get(l.studentId) || []; arr.push(l); linksByStudent.set(l.studentId, arr)
  }

  let count=0, created=0, updated=0
  const seenStudentIds = new Set<string>()
  for (const row of parsed.rows) {
    let existing = (row.nisn && byNisn.get(row.nisn)) || (row.nis && byNis.get(row.nis)) || null
    const payload = { schoolId:u.schoolId, schoolYearId, nis:row.nis, nisn:row.nisn, name:row.name, gender:row.jk, birthPlace:row.birthPlace, birthDate:row.birthDate, religion:row.religion, address:row.address, rt:row.rt, rw:row.rw, hamlet:row.hamlet, village:row.village, district:row.district, fatherName:row.fatherName, motherName:row.motherName, fatherJob:row.fatherJob, motherJob:row.motherJob, rombelSource:row.rombel }
    let studentId = ''
    if (existing) {
      studentId = existing.id
      await db.update(students).set(payload).where(eq(students.id, existing.id))
      updated++
    } else {
      studentId = newId()
      await db.insert(students).values({ id: studentId, ...payload })
      const s = { id: studentId, ...payload }
      if (s.nisn) byNisn.set(s.nisn, s); if (s.nis) byNis.set(s.nis, s)
      created++
    }
    seenStudentIds.add(studentId)
    const classId = rombelMap.get(row.rombel)
    if (classId) {
      const cs = linkByClassStudent.get(classId + '::' + studentId)
      if (cs) {
        if (cs.status !== 'aktif' || cs.leftAt) await db.update(classStudents).set({ status:'aktif', leftAt: null }).where(eq(classStudents.id, cs.id))
        cs.status = 'aktif'; cs.leftAt = null
      } else {
        const oldLinks = (linksByStudent.get(studentId) || []).filter((ol:any) => ol.classId !== classId && ol.status === 'aktif')
        for (const ol of oldLinks) { await db.update(classStudents).set({ status:'mutasi', leftAt: new Date().toISOString() }).where(eq(classStudents.id, ol.id)); ol.status='mutasi' }
        const newLink = { id:newId(), classId, studentId, absentS:0, absentI:0, absentA:0, status:'aktif', leftAt:null }
        await db.insert(classStudents).values(newLink)
        linkByClassStudent.set(classId + '::' + studentId, newLink)
        const arr = linksByStudent.get(studentId) || []; arr.push(newLink); linksByStudent.set(studentId, arr)
      }
    }
    count++
  }
  // students in this school year but not in file -> mark mutasi (not deleted)
  let markedMutasi = 0
  for (const link of allLinks as any[]) {
    if (!seenStudentIds.has(link.studentId) && link.status === 'aktif') {
      await db.update(classStudents).set({ status:'mutasi', leftAt: new Date().toISOString() }).where(eq(classStudents.id, link.id))
      link.status = 'mutasi'
      markedMutasi++
    }
  }
  return c.json({ ok:true, imported:count, created, updated, markedMutasi, rombels:parsed.rombels, schoolYear: sy.label, schoolYearId })
})

app.get('/api/classes', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB)
  let cls
  if ((u as any).classId) {
    cls = await db.select().from(classes).where(and(eq(classes.schoolId,u.schoolId), eq(classes.id, (u as any).classId)))
  } else if (u.role==='admin') {
    cls = await db.select().from(classes).where(eq(classes.schoolId,u.schoolId))
  } else {
    const mine = await db.select().from(classTeachers).where(eq(classTeachers.userId,u.id))
    const ids = mine.map(m=>m.classId); cls = ids.length ? await db.select().from(classes).where(and(eq(classes.schoolId,u.schoolId), inArray(classes.id, ids))) : []
  }
  return c.json({ classes: cls })
})
app.post('/api/classes/:id/claim', async (c) => {
  const u=needUser(c); const body=await c.req.json<any>(); const db=getDb(c.env.DB)
  const cls = (await db.select().from(classes).where(and(eq(classes.id,c.req.param('id')), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if (!cls) return c.json({error:'Kelas tidak ditemukan'},404)
  if (String(body.token||'').toUpperCase() !== cls.token.toUpperCase()) return c.json({error:'Token salah'},400)
  const exists = (await db.select().from(classTeachers).where(and(eq(classTeachers.classId,cls.id), eq(classTeachers.userId,u.id))).limit(1))[0]
  if (!exists) await db.insert(classTeachers).values({ id:newId(), classId:cls.id, userId:u.id, isHomeroom:true })
  return c.json({ok:true})
})

app.put('/api/class-students/:id/status', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const id=c.req.param('id'); const body=await c.req.json<any>()
  const row=(await db.select().from(classStudents).where(eq(classStudents.id,id)).limit(1))[0]
  if(!row) return c.json({error:'Not found'},404)
  const cls=(await db.select().from(classes).where(and(eq(classes.id,row.classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Forbidden'},403)
  const status = ['aktif','mutasi','keluar','lulus'].includes(body.status) ? body.status : 'aktif'
  await db.update(classStudents).set({ status, leftAt: status==='aktif'?null:new Date().toISOString() }).where(eq(classStudents.id,id))
  return c.json({ok:true})
})

app.get('/api/classes/:id/students', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const rows = await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.status,'aktif')))
  return c.json({ class: cls, students: rows.map(r=>({ ...r.s, classStudentId:r.cs.id, absentS:r.cs.absentS, absentI:r.cs.absentI, absentA:r.cs.absentA, status:r.cs.status })) })
})

app.get('/api/classes/:id/subjects', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const rows = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  return c.json({ subjects: rows.map(r=>({ ...r.s, classSubjectId:r.cs.id, kkm:r.cs.kkm, active:r.cs.active, sortOrder:r.cs.sortOrder })) })
})

app.post('/api/classes/:id/subjects/setup', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const body=await c.req.json<any>(); const kkm = Number(body.kkm||60)
  const defaults = ['PAIBP','PKn','B. IND','MTK','IPAS','PJOK','B. ING','SENI RUPA','KKA','B. SUN','PLH']
  const existing = await db.select().from(classSubjects).where(eq(classSubjects.classId,classId))
  if (existing.length===0) {
    for (let i=0;i<defaults.length;i++){
      const name=defaults[i]; const sid=newId();
      await db.insert(subjects).values({ id:sid, schoolId:u.schoolId, name, sortOrder:i })
      await db.insert(classSubjects).values({ id:newId(), classId, subjectId:sid, kkm, active:true, sortOrder:i })
    }
  } else {
    for (const row of existing) await db.update(classSubjects).set({ kkm }).where(eq(classSubjects.id,row.id))
  }
  return c.json({ok:true})
})

app.get('/api/classes/:id/grades', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id'); const semesterId=String(c.req.query('semesterId')||'')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const studs = await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.status,'aktif')))
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const g = semesterId ? await db.select().from(grades).where(eq(grades.semesterId,semesterId)) : []
  const gradeMap = new Map(g.map(x=>[`${x.classStudentId}:${x.classSubjectId}`, x.score]))
  const rows = studs.map(r=>{
    const scores = subs.map(sub=>({ classSubjectId: sub.cs.id, subjectName: sub.s.name, kkm: sub.cs.kkm, score: (gradeMap.get(`${r.cs.id}:${sub.cs.id}`) ?? null) as number|null }))
    const total = scores.reduce((a,b)=>a+(b.score??0),0)
    return { classStudentId:r.cs.id, studentId:r.s.id, name:r.s.name, nisn:r.s.nisn, scores, total }
  })
  // rank
  const rank = calcTotalRank(rows.map(r=>({studentId:r.classStudentId, scores:r.scores.map(s=>s.score)})))
  const withRank = rows.map(r=>({ ...r, rank: rank.get(r.classStudentId)?.rank ?? null }))
  return c.json({ class:cls, subjects: subs.map(s=>({classSubjectId:s.cs.id,name:s.s.name,kkm:s.cs.kkm,active:s.cs.active})), students: withRank })
})

app.put('/api/grades', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const body=await c.req.json<any>()
  // basic ownership through classStudent -> class -> school
  const cs = (await db.select().from(classStudents).where(eq(classStudents.id, body.classStudentId)).limit(1))[0]
  if(!cs) return c.json({error:'Not found'},404)
  const cls=(await db.select().from(classes).where(and(eq(classes.id,cs.classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Forbidden'},403)
  const existing = (await db.select().from(grades).where(and(eq(grades.classStudentId,body.classStudentId), eq(grades.classSubjectId,body.classSubjectId), eq(grades.semesterId,body.semesterId))).limit(1))[0]
  if (existing) await db.update(grades).set({ score: body.score===''?null:Number(body.score) }).where(eq(grades.id, existing.id))
  else await db.insert(grades).values({ id:newId(), classStudentId:body.classStudentId, classSubjectId:body.classSubjectId, semesterId:body.semesterId, score: body.score===''?null:Number(body.score) })
  return c.json({ok:true})
})
app.get('/api/classes/:id/tps', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const ctps = await db.select().from(classTps).where(eq(classTps.classId,classId))
  const tpRows = ctps.length ? await db.select().from(tps).where(inArray(tps.id, ctps.map(x=>x.tpId).filter(Boolean) as string[])) : []
  const tpMap = new Map(tpRows.map(t=>[t.id,t]))
  return c.json({ class:cls, subjects: subs.map(s=>({ classSubjectId:s.cs.id, subjectId:s.s.id, name:s.s.name, kkm:s.cs.kkm })), classTps: ctps.map(x=>({ ...x, text: x.customText || tpMap.get(x.tpId||'')?.text || '' })) })
})

app.post('/api/classes/:id/tps/seed', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const { TP_SEED_FASE_C } = await import('../lib/tp-seed-fase-c')
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  let created=0
  for (const sub of subs) {
    const seeds = TP_SEED_FASE_C.filter(s=>s.subjectName.toLowerCase()===sub.s.name.toLowerCase() && s.phase===cls.phase)
    for (const seed of seeds) {
      const exists = (await db.select().from(classTps).where(and(eq(classTps.classId,classId), eq(classTps.subjectId, sub.s.id))).limit(200)).find(r=>r.customText===seed.text)
      if (exists) continue
      await db.insert(classTps).values({ id:newId(), classId, tpId:null, subjectId: sub.s.id, active:true, customText: seed.text, sortOrder: seed.sortOrder })
      created++
    }
  }
  return c.json({ok:true, created})
})

app.post('/api/classes/:id/tps', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id'); const body=await c.req.json<any>()
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  await db.insert(classTps).values({ id:newId(), classId, tpId:null, subjectId: body.subjectId, active:true, customText: body.text, sortOrder: Number(body.sortOrder||0) })
  return c.json({ok:true})
})

app.put('/api/class-tps/:id', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const id=c.req.param('id'); const body=await c.req.json<any>()
  const row=(await db.select().from(classTps).where(eq(classTps.id,id)).limit(1))[0]
  if(!row) return c.json({error:'Not found'},404)
  const cls=(await db.select().from(classes).where(and(eq(classes.id,row.classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Forbidden'},403)
  await db.update(classTps).set({ customText: body.text ?? row.customText, active: body.active ?? row.active }).where(eq(classTps.id,id))
  return c.json({ok:true})
})

app.get('/api/classes/:id/notes', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id'); const semesterId=String(c.req.query('semesterId')||'')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const studs = await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.status,'aktif')))
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const g = semesterId ? await db.select().from(grades).where(eq(grades.semesterId,semesterId)) : []
  const gradeMap = new Map(g.map(x=>[`${x.classStudentId}:${x.classSubjectId}`, x.score]))
  const notes = semesterId ? await db.select().from(reportNotes).where(eq(reportNotes.semesterId,semesterId)) : []
  const noteMap = new Map(notes.map(n=>[n.classStudentId,n]))
  const rows = studs.map(r=>{
    const scores=subs.map(sub=>({name:sub.s.name, score:(gradeMap.get(`${r.cs.id}:${sub.cs.id}`) ?? null) as number|null, kkm:sub.cs.kkm}))
    const total=scores.reduce((a,b)=>a+(b.score??0),0)
    return { classStudentId:r.cs.id, name:r.s.name, total, scores, absentS:r.cs.absentS, absentI:r.cs.absentI, absentA:r.cs.absentA, note: noteMap.get(r.cs.id)?.teacherNote||'', promotionStatus: noteMap.get(r.cs.id)?.promotionStatus||'' }
  })
  const ranked = calcTotalRank(rows.map(r=>({studentId:r.classStudentId, scores:r.scores.map(s=>s.score)})))
  return c.json({ students: rows.map(r=>({ ...r, rank: ranked.get(r.classStudentId)?.rank ?? null })) })
})

app.put('/api/notes', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const body=await c.req.json<any>()
  const cs=(await db.select().from(classStudents).where(eq(classStudents.id, body.classStudentId)).limit(1))[0]
  if(!cs) return c.json({error:'Not found'},404)
  const cls=(await db.select().from(classes).where(and(eq(classes.id,cs.classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Forbidden'},403)
  const existing=(await db.select().from(reportNotes).where(and(eq(reportNotes.classStudentId,body.classStudentId), eq(reportNotes.semesterId,body.semesterId))).limit(1))[0]
  if(existing) await db.update(reportNotes).set({ teacherNote: body.teacherNote ?? existing.teacherNote, promotionStatus: body.promotionStatus ?? existing.promotionStatus }).where(eq(reportNotes.id, existing.id))
  else await db.insert(reportNotes).values({ id:newId(), classStudentId:body.classStudentId, semesterId:body.semesterId, teacherNote:body.teacherNote||'', promotionStatus: body.promotionStatus||null })
  return c.json({ok:true})
})

app.post('/api/classes/:id/notes/generate', async (c) => {
  const u=needUser(c); const db=getDb(c.env.DB); const classId=c.req.param('id'); const body=await c.req.json<any>(); const semesterId=String(body.semesterId||'')
  try { const __u = (c as any).get('user'); if (__u) assertClassAccess(__u, classId) } catch(e){ if(e instanceof Response) return e as any; throw e }
  const cls=(await db.select().from(classes).where(and(eq(classes.id,classId), eq(classes.schoolId,u.schoolId))).limit(1))[0]
  if(!cls) return c.json({error:'Not found'},404)
  const sem=(await db.select().from(semesters).where(eq(semesters.id,semesterId)).limit(1))[0]
  const studs = await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.status,'aktif')))
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const g = await db.select().from(grades).where(eq(grades.semesterId,semesterId))
  const gradeMap = new Map(g.map(x=>[`${x.classStudentId}:${x.classSubjectId}`, x.score]))
  const rows = studs.map(r=>{
    const scores=subs.map(sub=>({name:sub.s.name, score:(gradeMap.get(`${r.cs.id}:${sub.cs.id}`) ?? null) as number|null}))
    const total=scores.reduce((a,b)=>a+(b.score??0),0)
    const valid=scores.filter(s=>s.score!=null) as {name:string;score:number}[]
    const strong=[...valid].sort((a,b)=>b.score-a.score)[0]
    const weak=[...valid].sort((a,b)=>a.score-b.score)[0]
    return { csId:r.cs.id, name:r.s.name, total, strong, weak, absentS:r.cs.absentS, absentI:r.cs.absentI, absentA:r.cs.absentA }
  })
  const ranked = calcTotalRank(rows.map(r=>({studentId:r.csId, scores:subs.map(sub=>(gradeMap.get(`${r.csId}:${sub.cs.id}`) ?? null) as number|null)})))
  let count=0
  for (const r of rows) {
    const rank = ranked.get(r.csId)?.rank
    const parts = [] as string[]
    if (r.strong) parts.push(`memiliki pemahaman yang baik dalam ${r.strong.name}`)
    if (r.weak && r.weak.name !== r.strong?.name) parts.push(`perlu bimbingan lebih lanjut dalam ${r.weak.name}`)
    parts.push(`dengan total nilai ${r.total}${rank?` (peringkat ${rank})`:''}`)
    const att = (r.absentS+r.absentI+r.absentA)===0 ? 'kehadiran sangat baik' : `kehadiran perlu diperhatikan (S:${r.absentS}, I:${r.absentI}, A:${r.absentA})`
    parts.push(att)
    const note = `Ananda ${r.name.split(' ')[0]} ${parts.join(', ')}.`
    const existing=(await db.select().from(reportNotes).where(and(eq(reportNotes.classStudentId,r.csId), eq(reportNotes.semesterId,semesterId))).limit(1))[0]
    const promotion = sem?.name==='Genap' ? (existing?.promotionStatus || '') : null
    if(existing) await db.update(reportNotes).set({ teacherNote: note, promotionStatus: promotion }).where(eq(reportNotes.id, existing.id))
    else await db.insert(reportNotes).values({ id:newId(), classStudentId:r.csId, semesterId, teacherNote: note, promotionStatus: promotion })
    count++
  }
  return c.json({ok:true, generated:count})
})

app.get('/api/print/rekap/:classId', async (c) => {
  const semesterId = String(c.req.query('semesterId') || '')
  const db = getDb(c.env.DB); const classId = c.req.param('classId')
  const cls = (await db.select().from(classes).where(eq(classes.id,classId)).limit(1))[0]
  if(!cls) return c.text('Not found',404)
  const school = (await db.select().from(schools).where(eq(schools.id, cls.schoolId)).limit(1))[0]
  const studs = await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.status,'aktif')))
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const g = semesterId ? await db.select().from(grades).where(eq(grades.semesterId,semesterId)) : []
  const gradeMap = new Map(g.map(x=>[`${x.classStudentId}:${x.classSubjectId}`, x.score]))
  const rows = studs.map(r=>{
    const scores=subs.map(sub=> (gradeMap.get(`${r.cs.id}:${sub.cs.id}`) ?? null) as number|null)
    return { name:r.s.name, scores, total:scores.reduce<number>((a,b)=>a+(b??0),0), id:r.cs.id }
  })
  const ranked = calcTotalRank(rows.map(r=>({studentId:r.id,scores:r.scores})))
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>Rekap Nilai</title>
  <style>body{font-family:Arial,sans-serif;padding:16px} table{border-collapse:collapse;width:100%;font-size:12px} th,td{border:1px solid #000;padding:4px} h2,h3,p{margin:4px 0} @media print{button{display:none} @page{size:A4 landscape;margin:10mm}}</style></head><body>
  <button onclick="window.print()">Print / Save PDF</button>
  <h2>Rekap Nilai - ${school?.name||''}</h2>
  <p>Kelas/Rombel: ${cls.rombel} (${cls.gradeLevel})</p>
  <table><thead><tr><th>No</th><th>Nama</th>${subs.map(s=>`<th>${s.s.name}</th>`).join('')}<th>Jumlah</th><th>Rank</th></tr></thead>
  <tbody>${rows.map((r,i)=>`<tr><td>${i+1}</td><td>${r.name}</td>${r.scores.map(s=>`<td>${s??''}</td>`).join('')}<td>${r.total}</td><td>${ranked.get(r.id)?.rank??''}</td></tr>`).join('')}</tbody></table>
  </body></html>`
  return c.html(html)
})

app.get('/api/print/rapor/:classId/:classStudentId', async (c) => {
  const semesterId = String(c.req.query('semesterId') || '')
  const db = getDb(c.env.DB); const classId=c.req.param('classId'); const csId=c.req.param('classStudentId')
  const cls=(await db.select().from(classes).where(eq(classes.id,classId)).limit(1))[0]
  if(!cls) return c.text('Not found',404)
  const school=(await db.select().from(schools).where(eq(schools.id,cls.schoolId)).limit(1))[0]
  const sy=(await db.select().from(schoolYears).where(eq(schoolYears.id,cls.schoolYearId)).limit(1))[0]
  const sem = semesterId ? (await db.select().from(semesters).where(eq(semesters.id,semesterId)).limit(1))[0] : null
  const row = (await db.select({ cs: classStudents, s: students }).from(classStudents).innerJoin(students, eq(classStudents.studentId, students.id)).where(and(eq(classStudents.classId,classId), eq(classStudents.id,csId))).limit(1))[0]
  if(!row) return c.text('Not found',404)
  const subs = await db.select({ cs: classSubjects, s: subjects }).from(classSubjects).innerJoin(subjects, eq(classSubjects.subjectId, subjects.id)).where(eq(classSubjects.classId,classId))
  const g = semesterId ? await db.select().from(grades).where(eq(grades.semesterId,semesterId)) : []
  const gradeMap = new Map(g.map(x=>[`${x.classStudentId}:${x.classSubjectId}`, x.score]))
  const ctps = await db.select().from(classTps).where(eq(classTps.classId,classId))
  const tpsBySubject = new Map<string, string[]>()
  for (const t of ctps.filter(x=>x.active!==false)) { const arr=tpsBySubject.get(t.subjectId)||[]; arr.push((t.customText||'') as string); tpsBySubject.set(t.subjectId, arr) }
  const noteRow = semesterId ? (await db.select().from(reportNotes).where(and(eq(reportNotes.classStudentId,row.cs.id), eq(reportNotes.semesterId,semesterId))).limit(1))[0] : null
  const teacherNote = noteRow?.teacherNote || '-'
  const promotion = noteRow?.promotionStatus || 'Naik / Tinggal kelas ...'
  const scoreRows = subs.map((sub,i)=>{
    const score=(gradeMap.get(`${row.cs.id}:${sub.cs.id}`) ?? null) as number|null
    const tpList = ((tpsBySubject.get(sub.s.id)||[]) as string[]).filter(Boolean); const desc = buildDescription(score, sub.cs.kkm, { high: tpList[0] || sub.s.name, low: tpList[1] || tpList[0] || sub.s.name })
    return { no:i+1, name:sub.s.name, score, desc }
  })
  const isGenap = sem?.name === 'Genap'
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>Rapor - ${row.s.name}</title>
  <style>body{font-family:Arial,sans-serif;padding:16px;color:#000} table{border-collapse:collapse;width:100%;font-size:12px} th,td{border:1px solid #000;padding:4px;vertical-align:top} h2,h3,p{margin:4px 0} .header{margin-bottom:10px} .small{font-size:12px} @media print{button{display:none} @page{size:A4 portrait;margin:12mm}} </style></head><body>
  <button onclick="window.print()">Print / Save PDF</button>
  <h2 style="text-align:center">LAPORAN HASIL BELAJAR (RAPOR)</h2>
  <table style="border:none;margin-bottom:8px"><tr><td style="border:none;width:60%">
  <div class="small">Nama Peserta Didik: <b>${row.s.name}</b></div>
  <div class="small">NISN / NIS: ${row.s.nisn||'-'} / ${row.s.nis||'-'}</div>
  <div class="small">Nama Sekolah: ${school?.name||''}</div>
  <div class="small">Alamat Sekolah: ${school?.address||''}</div>
  </td><td style="border:none">
  <div class="small">Kelas: ${cls.gradeLevel}</div>
  <div class="small">Fase: ${cls.phase}</div>
  <div class="small">Semester: ${sem?.name||''}</div>
  <div class="small">Tahun Pelajaran: ${sy?.label||''}</div>
  </td></tr></table>
  <table><thead><tr><th>No</th><th>Mata Pelajaran</th><th>Nilai Akhir</th><th>Capaian Kompetensi</th></tr></thead>
  <tbody>${scoreRows.map(r=>`<tr><td>${r.no}</td><td>${r.name}</td><td style="text-align:center">${r.score??''}</td><td>${r.desc}</td></tr>`).join('')}</tbody></table>
  <br/>
  <table><tr><th style="width:30%">Kokurikuler</th><td>-</td></tr></table>
  <br/>
  <table><thead><tr><th>No</th><th>Ekstrakurikuler</th><th>Keterangan</th></tr></thead><tbody><tr><td>1</td><td>-</td><td>-</td></tr></tbody></table>
  <br/>
  <table><tr><td style="width:60%"><b>Catatan Wali Kelas</b><br/>${teacherNote}</td><td><b>Tanggapan Orang Tua/Wali Murid</b><br/><br/></td></tr></table>
  <br/>
  <table><tr><td style="width:40%"><b>Ketidakhadiran</b><br/>Sakit: ${row.cs.absentS} hari<br/>Izin: ${row.cs.absentI} hari<br/>Tanpa Keterangan: ${row.cs.absentA} hari</td>
  <td>${isGenap?`<b>Keputusan:</b><br/>Berdasarkan pencapaian seluruh kompetensi peserta didik dinyatakan:<br/><br/>${promotion}`:' '}</td></tr></table>
  <br/>
  <table style="border:none"><tr><td style="border:none;width:50%">Orang Tua/Wali,<br/><br/><br/>____________________</td>
  <td style="border:none"> ${school?.regency||''}, ${sem?.reportDate||''}<br/>Wali Kelas,<br/><br/><br/>____________________</td></tr>
  <tr><td style="border:none"></td><td style="border:none"><br/>Mengetahui,<br/>Kepala Sekolah<br/><br/><br/><b>${school?.principalName||''}</b><br/>NIP. ${school?.principalNip||''}</td></tr></table>
  </body></html>`
  return c.html(html)
})






