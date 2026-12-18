import { useEffect, useState } from 'react'

type User = { id: string; schoolId: string; role: 'admin' | 'teacher'; name: string; email: string }
const api = async (path: string, opts: RequestInit = {}) => {
  const res = await fetch(path, { headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) }, credentials: 'include', ...opts })
  const data = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error((data as any).error || 'Error')
  return data
}

export default function App() {
  const [user, setUser] = useState<User | null>(null)
  const [school, setSchool] = useState<any>(null)
  const [page, setPageState] = useState(() => localStorage.getItem('rw_page') || 'home')
  const setPage = (p:any) => { const next = typeof p === 'function' ? p(localStorage.getItem('rw_page') || 'home') : p; localStorage.setItem('rw_page', next); setPageState(next) }
  const [msg, setMsg] = useState('')
  const [years, setYears] = useState<any[]>([])
  const [sems, setSems] = useState<any[]>([])
  const [classes, setClasses] = useState<any[]>([])
  const [selectedClass, setSelectedClass] = useState<any>(null)
  const [students, setStudents] = useState<any[]>([])
  const [subjects, setSubjects] = useState<any[]>([])
  const [gradeRows, setGradeRows] = useState<any[]>([])
  const [semesterId, setSemesterId] = useState('')
  const [authChecked, setAuthChecked] = useState(false)

  async function refresh() {
    try {
      const me: any = await api('/api/me')
      setUser(me.user); setSchool(me.school)
      const y: any = await api('/api/school-years'); setYears(y.years||[]); setSems(y.semesters||[])
      const cls: any = await api('/api/classes'); setClasses(cls.classes||[])
      setPageState(p => { const next = (p==='home' && me.user?.role==='admin') ? 'school' : p; localStorage.setItem('rw_page', next); return next })
    } catch {
      setUser(null); setSchool(null)
    } finally {
      setAuthChecked(true)
    }
  }
  useEffect(() => { refresh() }, [])

  async function loadClass(cls: any) {
    setSelectedClass(cls)
    const st: any = await api(`/api/classes/${cls.id}/students`)
    setStudents(st.students || [])
    const sub: any = await api(`/api/classes/${cls.id}/subjects`)
    setSubjects(sub.subjects || [])
  }
  async function loadGrades(clsId: string, semId: string) {
    if (!clsId || !semId) return
    const g: any = await api(`/api/classes/${clsId}/grades?semesterId=${encodeURIComponent(semId)}`)
    setGradeRows(g.students || []); setSubjects(g.subjects || [])
  }

  async function doLogout() { await api('/api/auth/logout', { method: 'POST' }); localStorage.removeItem('rw_page'); setUser(null); setSchool(null); setPageState('home') }

  if (!authChecked) return <main style={{fontFamily:'sans-serif',padding:16}}><p>Memuat...</p></main>
  if (!user) return <Auth onDone={refresh} />

  const activePage = (user.role === 'admin' && page === 'home') ? 'school' : page
  const NavBtn = ({ id, label }: { id: string; label: string }) => (
    <div><button onClick={() => setPage(id)} style={{ width: '100%', textAlign: 'left', padding: 6, marginBottom: 4, fontWeight: activePage===id ? 'bold' : 'normal' }}>{label}</button></div>
  )

  return (
    <div style={{ minHeight: '100vh' }}>
      <div style={{ padding: '12px 20px', borderBottom: '1px solid #ccc', background: '#fafafa', display:'flex', justifyContent:'space-between', gap:12, flexWrap:'wrap' }}>
        <div><b>Rapor Web</b>{school?.name ? ` - ${school.name}` : ''}{school?.npsn ? ` (NPSN ${school.npsn})` : ''}</div>
        <div>Login: {user.name} ({user.role})</div>
      </div>
      <div style={{ display: 'flex', minHeight: 'calc(100vh - 49px)' }}>
        <aside style={{ width: 220, borderRight: '1px solid #ccc', padding: 16, boxSizing: 'border-box', background:'#fcfcfc' }}>
          <div style={{ marginBottom: 10, fontSize:12, color:'#555', textTransform:'uppercase', letterSpacing:0.5 }}>Menu</div>
          {user.role !== 'admin' && <NavBtn id="home" label="Home" />}
          {user.role === 'admin' && <NavBtn id="school" label="Data Sekolah" />}
          {user.role === 'admin' && <NavBtn id="admin" label="Data Siswa" />}
          <NavBtn id="classes" label="Kelas / Rombel" />
          {user.role !== 'admin' && <NavBtn id="grades" label="Nilai & Cetak" />}
          <hr />
          <div><button onClick={doLogout} style={{ width: '100%', textAlign: 'left', padding: 6 }}>Logout</button></div>
        </aside>
        <main style={{ flex: 1, padding: 20, minWidth: 0, maxWidth: 1100 }}>
          {msg && <div style={{position:'fixed',top:10,left:'50%',transform:'translateX(-50%)',background:'#f5f5f5',border:'1px solid #999',padding:'6px 10px',maxWidth:360,whiteSpace:'pre-line',fontSize:11,zIndex:999}}><div style={{display:'flex',justifyContent:'space-between',gap:8}}><b style={{whiteSpace:'pre-line'}}>{msg}</b><button onClick={()=>setMsg('')} style={{padding:'0 6px'}}>x</button></div></div>}

          {activePage === 'home' && <div>
            <h2>Home</h2>
            <p>Alur:</p>
            <ol>
              <li>Admin: isi identitas sekolah</li>
              <li>Admin: buat tahun ajaran, upload Dapodik (rombel otomatis)</li>
              <li>Guru: daftar/login, klaim kelas pakai token</li>
              <li>Guru: setup mapel + KKM, input nilai</li>
              <li>Cetak print view (rapor/rekap)</li>
            </ol>
            <p>Status: {years.length} tahun ajaran, {classes.length} kelas.</p>
          </div>}

          {activePage === 'school' && user.role === 'admin' && <SchoolForm school={school} onSaved={async()=>{setMsg('Tersimpan'); await refresh()}} />}
          {activePage === 'admin' && user.role === 'admin' && <AdminPanel years={years} sems={sems} onDone={async(m?:string)=>{ if(m) setMsg(m); await refresh() }} />}
          {activePage === 'classes' && <ClassesPage user={user} classes={classes} onPick={async (c:any)=>{await loadClass(c); setPage('classDetail')}} />}
          {activePage === 'classDetail' && selectedClass && <ClassDetail cls={selectedClass} students={students} subjects={subjects} sems={sems} years={years} onSetup={async()=>{await api(`/api/classes/${selectedClass.id}/subjects/setup`,{method:'POST',body:JSON.stringify({kkm:60})}); await loadClass(selectedClass); setMsg('Mapel default dibuat')}} onReload={()=>loadClass(selectedClass)} />}
          {activePage === 'grades' && <GradesPage classes={classes} sems={sems} years={years} semesterId={semesterId} setSemesterId={setSemesterId} selectedClass={selectedClass} setSelectedClass={setSelectedClass} subjects={subjects} gradeRows={gradeRows} onLoadClass={async (c:any)=>{setSelectedClass(c); await loadClass(c); if(semesterId) await loadGrades(c.id, semesterId)}} onLoadGrades={loadGrades} onSave={async (p:any)=>{await api('/api/grades',{method:'PUT',body:JSON.stringify(p)}); if(selectedClass&&semesterId) await loadGrades(selectedClass.id, semesterId)}} />}
        </main>
      </div>
    </div>
  )
}

function Auth({ onDone }: { onDone: () => void }) {
  const [mode, setMode] = useState<'login'|'register'|'class'>('login')
  const [f, setF] = useState<any>({})
  const [err, setErr] = useState('')
  const set = (k:string,v:string)=>setF((s:any)=>({...s,[k]:v}))
  async function submit(e:any){ e.preventDefault(); setErr(''); try {
    if(mode==='login') await api('/api/auth/login',{method:'POST',body:JSON.stringify({email:f.email,password:f.password})})
    else if(mode==='register') await api('/api/auth/register-admin',{method:'POST',body:JSON.stringify({name:f.name,email:f.email,password:f.password,licenseCode:f.licenseCode,schoolName:f.schoolName})})
    else await api('/api/auth/class-login',{method:'POST',body:JSON.stringify({token:f.token})})
    onDone()
  } catch(e:any){ setErr(e.message) } }
  return <main style={{fontFamily:'sans-serif',padding:16,maxWidth:480,margin:'40px auto'}}>
    <h1>Rapor Web</h1>
    <p>
      <button onClick={()=>setMode('login')}>Login Admin</button>{' '}
      <button onClick={()=>setMode('register')}>Daftar Admin Sekolah</button>{' '}
      <button onClick={()=>setMode('class')}>Masuk dengan Token Kelas</button>
    </p>
    {err && <p style={{color:'red'}}>{err}</p>}
    <form onSubmit={submit}>
      {mode==='register' && <p><label>Nama Admin<br/><input value={f.name||''} onChange={e=>set('name',e.target.value)} required/></label></p>}
      {mode==='register' && <p><label>Nama Sekolah<br/><input value={f.schoolName||''} onChange={e=>set('schoolName',e.target.value)}/></label></p>}
      {mode==='register' && <p><label>Kode Lisensi<br/><input value={f.licenseCode||''} onChange={e=>set('licenseCode',e.target.value)} required/></label></p>}
      {mode!=='class' && <p><label>Email<br/><input type="email" value={f.email||''} onChange={e=>set('email',e.target.value)} required/></label></p>}
      {mode!=='class' && <p><label>Password<br/><input type="password" value={f.password||''} onChange={e=>set('password',e.target.value)} required/></label></p>}
      {mode==='class' && <p><label>Token Kelas (dari Admin Sekolah)<br/><input value={f.token||''} onChange={e=>set('token',e.target.value)} required/></label></p>}
      <button type="submit">{mode==='class' ? 'Masuk Kelas' : (mode==='login' ? 'Login' : 'Daftar')}</button>
    </form>
    {mode==='register' && <p><small>Demo license: <code>RAPOR-DEMO-2026</code></small></p>}
    {mode==='class' && <p><small>Guru tidak perlu daftar. Minta token kelas ke Admin Sekolah.</small></p>}
  </main>
}

function SchoolForm({ school, onSaved }: any) {
  const [f,setF]=useState<any>(school||{})
  const [lookupMsg,setLookupMsg]=useState('')
  const [looking,setLooking]=useState(false)
  useEffect(()=>setF(school||{}),[school])
  const set=(k:string,v:string)=>setF((s:any)=>({...s,[k]:v}))
  const fields: [string,string][] = [
    ['name','Nama Sekolah'],['npsn','NPSN'],['email','Email'],['address','Alamat'],
    ['village','Desa/Kelurahan'],['district','Kecamatan'],['regency','Kabupaten/Kota'],
    ['principalName','Nama Kepala Sekolah'],['principalNip','NIP Kepala Sekolah'],
  ]
  async function lookupNpsn() {
    const npsn = (f.npsn||'').trim()
    if (!npsn) { setLookupMsg('Isi NPSN dulu.'); return }
    setLooking(true); setLookupMsg('')
    try {
      const data:any = await api(`/api/school-lookup?npsn=${encodeURIComponent(npsn)}`)
      setF((s:any)=>({ ...s, ...data }))
      setLookupMsg('Data sekolah ditemukan. Cek lalu Simpan.')
    } catch (e:any) { setLookupMsg(e.message || 'Gagal ambil data') }
    finally { setLooking(false) }
  }
  return <form onSubmit={async(e)=>{e.preventDefault(); await api('/api/school',{method:'PUT',body:JSON.stringify(f)}); onSaved()}}>
    <h2>Identitas Sekolah</h2>
    <div style={{display:'grid',gridTemplateColumns:'repeat(auto-fit, minmax(260px, 1fr))',gap:'0 16px',maxWidth:900}}>
      {fields.map(([k,label])=>(
        <label key={k}>{label}
          {k==='npsn' ? (
            <div style={{display:'flex',gap:6}}>
              <input value={f[k]||''} onChange={e=>set(k,e.target.value)} />
              <button type="button" onClick={lookupNpsn} disabled={looking}>{looking?'Mencari...':'Ambil Data'}</button>
            </div>
          ) : (
            <input value={f[k]||''} onChange={e=>set(k,e.target.value)} />
          )}
        </label>
      ))}
    </div>
    {lookupMsg && <p><small>{lookupMsg}</small></p>}
    <div style={{marginTop:12}}><button type="submit">Simpan</button></div>
  </form>
}

function AdminPanel({ years, sems, onDone }: any) {
  const [file,setFile]=useState<File|null>(null)
  const [loading,setLoading]=useState(false)
  return <div>
    <h2>Import Data Siswa (Dapodik)</h2>
    <form onSubmit={async(e)=>{e.preventDefault(); if(!file || loading) return; setLoading(true); try { const fd=new FormData(); fd.append('file',file); const res=await fetch('/api/import/students',{method:'POST',body:fd,credentials:'include'}); const data:any=await res.json(); if(!res.ok) throw new Error(data.error||'Gagal import'); const rombels = [...(data.rombels||[])].sort((a:string,b:string)=>a.localeCompare(b,'id',{numeric:true,sensitivity:'base'})); const rombelList = rombels.join(', '); await onDone(`Import berhasil.\nTahun ajaran: ${data.schoolYear||'-'}\nTotal siswa diproses: ${data.imported ?? 0}\nSiswa baru: ${data.created ?? 0}\nSiswa diperbarui: ${data.updated ?? 0}\nDitandai mutasi: ${data.markedMutasi ?? 0}\nJumlah rombel: ${rombels.length}\nRombel: ${rombelList || '-'}`) } catch(err:any){ onDone(err.message) } finally { setLoading(false) } }} style={{display:'flex',gap:8,alignItems:'center',flexWrap:'wrap'}}>
      <input type="file" accept=".xlsx,.xls" onChange={e=>setFile(e.target.files?.[0]||null)}/>
      <button type="submit" disabled={loading}>{loading ? 'Menyimpan...' : 'Simpan'}</button>
    </form>

    <h3>Daftar Tahun Ajaran</h3>
    {years.length===0 ? <p>Belum ada data tahun ajaran.</p> : (
    <table>
      <thead><tr><th>Tahun Ajaran</th><th>Semester</th><th>ID</th><th>Aksi</th></tr></thead>
      <tbody>{years.map((y:any)=><tr key={y.id}>
        <td>{y.label}</td>
        <td>{sems.filter((s:any)=>s.schoolYearId===y.id).map((s:any)=>`${s.name}${s.reportDate?` (${s.reportDate})`:''}`).join(', ')}</td>
        <td><code>{y.id}</code></td>
        <td><button onClick={async(e:any)=>{ if(!confirm(`Hapus tahun ajaran ${y.label}? Data kelas/siswa/nilai di tahun ini ikut terhapus.`)) return; const btn=e.currentTarget as HTMLButtonElement; btn.disabled=true; btn.textContent='Menghapus...'; try { onDone('Menghapus tahun ajaran...'); await api(`/api/school-years/${y.id}`,{method:'DELETE'}); onDone('Tahun ajaran dihapus.'); } catch(err:any){ onDone(err.message); btn.disabled=false; btn.textContent='Hapus'; } }}>Hapus</button></td>
      </tr>)}</tbody>
    </table>
    )}
  </div>
}

function ClassesPage({ user, classes, onPick }: any) {
  return <div>
    <h2>Kelas / Rombel</h2>
    {user.role==='admin' && <p><small>Bagikan token kelas ke wali kelas. Guru masuk lewat menu “Masuk dengan Token Kelas”.</small></p>}
    <table>
      <thead><tr><th>Rombel</th><th>Kelas</th><th>Fase</th><th>Token Kelas</th><th>Aksi</th></tr></thead>
      <tbody>{classes.map((c:any)=><tr key={c.id}>
        <td>{c.rombel}</td><td>{c.gradeLevel}</td><td>{c.phase}</td><td><code>{c.token}</code></td>
        <td><button onClick={()=>onPick(c)}>Buka</button></td>
      </tr>)}</tbody>
    </table>
  </div>
}

function ClassDetail({ cls, students, subjects, onSetup, onReload }: any) {
  return <div>
    <h2>Detail Kelas: {cls.rombel} (Kelas {cls.gradeLevel}, Fase {cls.phase})</h2>
    <p>Token: <code>{cls.token}</code></p>
    <p><button onClick={onSetup}>Setup Mapel Default (KKM 60)</button> <button onClick={onReload}>Refresh</button></p>
    <h3>Mapel ({subjects.length})</h3>
    <ul>{subjects.map((s:any)=><li key={s.classSubjectId||s.id}>{s.name}  -  KKM {s.kkm}  -  {s.active?'aktif':'nonaktif'}</li>)}</ul>
    <h3>Siswa ({students.length})</h3>
    <table border={1} cellPadding={4} style={{borderCollapse:'collapse',width:'100%'}}>
      <thead><tr><th>No</th><th>NIS</th><th>NISN</th><th>Nama</th><th>L/P</th><th>TTL</th><th>Status</th><th>Aksi</th></tr></thead>
      <tbody>{students.map((s:any,i:number)=><tr key={s.classStudentId||s.id}><td>{i+1}</td><td>{s.nis}</td><td>{s.nisn}</td><td>{s.name}</td><td>{s.gender}</td><td>{s.birthPlace}, {s.birthDate}</td><td>{s.status||'aktif'}</td><td>{(s.status||'aktif')==='aktif' ? <button onClick={async()=>{await api('/api/class-students/'+s.classStudentId+'/status',{method:'PUT',body:JSON.stringify({status:'mutasi'})}); onReload()}}>Tandai Mutasi</button> : <button onClick={async()=>{await api('/api/class-students/'+s.classStudentId+'/status',{method:'PUT',body:JSON.stringify({status:'aktif'})}); onReload()}}>Aktifkan</button>}</td></tr>)}</tbody>
    </table>
  </div>
}

function GradesPage({ classes, sems, years, semesterId, setSemesterId, selectedClass, subjects, gradeRows, onLoadClass, onLoadGrades, onSave }: any) {
  return <div>
    <h2>Nilai</h2>
    <p>
      <label>Kelas <select value={selectedClass?.id||''} onChange={async e=>{const c=classes.find((x:any)=>x.id===e.target.value); if(c) await onLoadClass(c) }}><option value="">Pilih</option>{classes.map((c:any)=><option key={c.id} value={c.id}>{c.rombel}</option>)}</select></label>{' '}
      <label>Semester <select value={semesterId} onChange={async e=>{setSemesterId(e.target.value); if(selectedClass) await onLoadGrades(selectedClass.id, e.target.value)}}><option value="">Pilih</option>{sems.map((s:any)=>{const y=years.find((yy:any)=>yy.id===s.schoolYearId); return <option key={s.id} value={s.id}>{y?.label} - {s.name}</option>})}</select></label>
      {' '}<button onClick={()=>{ if(selectedClass&&semesterId) window.open(`/api/print/rekap/${selectedClass.id}?semesterId=${encodeURIComponent(semesterId)}`,'_blank') }}>Cetak Rekap (Print View)</button>
      {' '}<button onClick={async()=>{ if(!selectedClass) return alert('Pilih kelas'); const r:any=await api(`/api/classes/${selectedClass.id}/tps/seed`,{method:'POST'}); alert('TP dibuat: '+(r.created??0)) }}>Seed TP</button>
      {' '}<button onClick={async()=>{ if(!selectedClass||!semesterId) return alert('Pilih kelas & semester'); const r:any=await api(`/api/classes/${selectedClass.id}/notes/generate`,{method:'POST',body:JSON.stringify({semesterId})}); alert('Catatan dibuat: '+(r.generated??0)) }}>Generate Catatan</button>
    </p>
    {selectedClass && semesterId && subjects.length===0 && <p>Mapel belum disetup. Buka detail kelas lalu klik "Setup Mapel Default".</p>}
    {gradeRows.length>0 && <table border={1} cellPadding={4} style={{borderCollapse:'collapse',width:'100%'}}>
      <thead><tr><th>No</th><th>Nama</th>{subjects.map((s:any)=><th key={s.classSubjectId}>{s.name}</th>)}<th>Jumlah</th><th>Rank</th><th>Rapor</th></tr></thead>
      <tbody>{gradeRows.map((r:any,i:number)=><tr key={r.classStudentId}>
        <td>{i+1}</td><td>{r.name}</td>
        {r.scores.map((sc:any)=><td key={sc.classSubjectId}><input style={{width:50}} defaultValue={sc.score??''} onBlur={e=>onSave({classStudentId:r.classStudentId,classSubjectId:sc.classSubjectId,semesterId,score:e.target.value})} /></td>)}
        <td>{r.total}</td><td>{r.rank}</td>
        <td><button onClick={()=>window.open(`/api/print/rapor/${selectedClass.id}/${r.classStudentId}?semesterId=${encodeURIComponent(semesterId)}`,'_blank')}>Print</button></td>
      </tr>)}</tbody>
    </table>}
  </div>
}


















