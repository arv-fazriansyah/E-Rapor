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

  if (!authChecked) return <main style={{minHeight:'100vh',background:'#fafafa'}} />
  if (!user) return <Auth onDone={refresh} />

  const activePage = (user.role === 'admin' && page === 'home') ? 'school' : page
  const NavBtn = ({ id, label }: { id: string; label: string }) => (
    <div><button onClick={() => setPage(id)} style={{ width: '100%', textAlign: 'left', padding: 6, marginBottom: 4, fontWeight: activePage===id ? 'bold' : 'normal' }}>{label}</button></div>
  )

  return (
    <div style={{ minHeight: '100vh' }}>
      <div style={{ padding: '12px 20px', borderBottom: '1px solid #d0d0d0', background: '#fafafa', display:'flex', justifyContent:'space-between', gap:12, flexWrap:'wrap' }}>
        <div><b>E-Rapor</b>{school?.name ? ` - ${school.name}` : ''}{school?.npsn ? ` (NPSN ${school.npsn})` : ''}</div>
        <div>Login: {user.name} ({user.role})</div>
      </div>
      <div style={{ display: 'flex', minHeight: 'calc(100vh - 49px)' }}>
        <aside style={{ width: 220, borderRight: '1px solid #d0d0d0', padding: 16, boxSizing: 'border-box', background:'#fcfcfc' }}>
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
          {msg && <div style={{position:'fixed',top:10,left:'50%',transform:'translateX(-50%)',background:'#f5f5f5',border:'1px solid #d0d0d0',padding:'6px 10px',maxWidth:360,whiteSpace:'pre-line',fontSize:11,zIndex:999}}><div style={{display:'flex',justifyContent:'space-between',gap:8}}><b style={{whiteSpace:'pre-line'}}>{msg}</b><button onClick={()=>setMsg('')} style={{padding:'0 6px'}}>x</button></div></div>}

          {activePage === 'home' && <div>
            <h2 style={{marginBottom:4}}>Dashboard</h2>
            <p style={{color:'#555',marginTop:0,marginBottom:16}}>Ringkasan dan alur kerja pengelolaan rapor.</p>
            <div style={{display:'grid',gridTemplateColumns:'repeat(auto-fit,minmax(180px,1fr))',gap:12,marginBottom:20}}>
              <div style={{border:'1px solid #d0d0d0',background:'#fff',padding:'14px 16px'}}>
                <div style={{fontSize:12,color:'#666',marginBottom:4}}>Tahun Ajaran</div>
                <div style={{fontSize:24,fontWeight:700}}>{years.length}</div>
              </div>
              <div style={{border:'1px solid #d0d0d0',background:'#fff',padding:'14px 16px'}}>
                <div style={{fontSize:12,color:'#666',marginBottom:4}}>Kelas / Rombel</div>
                <div style={{fontSize:24,fontWeight:700}}>{classes.length}</div>
              </div>
              <div style={{border:'1px solid #d0d0d0',background:'#fff',padding:'14px 16px'}}>
                <div style={{fontSize:12,color:'#666',marginBottom:4}}>Sekolah</div>
                <div style={{fontSize:14,fontWeight:600}}>{school?.name || '-'}</div>
              </div>
            </div>
            <div style={{border:'1px solid #d0d0d0',background:'#fff',padding:'14px 16px'}}>
              <h3 style={{marginTop:0,marginBottom:10,fontSize:14}}>Alur Kerja</h3>
              <ol style={{margin:0,paddingLeft:18,color:'#333'}}>
                <li style={{marginBottom:6}}>Operator mengisi identitas sekolah.</li>
                <li style={{marginBottom:6}}>Operator membuat tahun ajaran dan import data Dapodik.</li>
                <li style={{marginBottom:6}}>Guru masuk menggunakan token kelas.</li>
                <li style={{marginBottom:6}}>Guru mengatur mapel, KKM, dan input nilai.</li>
                <li>Cetak rapor/rekap melalui print view.</li>
              </ol>
            </div>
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
  const [showPw, setShowPw] = useState(false)
  const [copied, setCopied] = useState(false)
  const [looking, setLooking] = useState(false)
  const [npsnFound, setNpsnFound] = useState(false)
  const set = (k:string,v:string)=>setF((s:any)=>({...s,[k]:v}))
  async function lookupNpsn() {
    const npsn = (f.npsn||'').trim()
    if (!npsn) { setErr('Isi NPSN dulu.'); return }
    setLooking(true); setErr('')
    try {
      const data:any = await api(`/api/school-lookup?npsn=${encodeURIComponent(npsn)}`)
      setF((s:any)=>({ ...s, npsn: data.npsn || s.npsn, schoolName: data.name || s.schoolName, schoolEmail: data.email || s.schoolEmail, address: data.address || s.address, village: data.village || s.village, district: data.district || s.district, regency: data.regency || s.regency }))
      setNpsnFound(true)
    } catch (e:any) { setNpsnFound(false); setErr(e.message || 'Gagal ambil data sekolah') }
    finally { setLooking(false) }
  }
  async function submit(e:any){ e.preventDefault(); setErr(''); try {
    if(mode==='login') await api('/api/auth/login',{method:'POST',body:JSON.stringify({email:f.email,password:f.password})})
    else if(mode==='register') await api('/api/auth/register-admin',{method:'POST',body:JSON.stringify({name:f.name,email:f.email,password:f.password,licenseCode:f.licenseCode,schoolName:f.schoolName,npsn:f.npsn,schoolEmail:f.schoolEmail,address:f.address,village:f.village,district:f.district,regency:f.regency})})
    else await api('/api/auth/class-login',{method:'POST',body:JSON.stringify({token:f.token})})
    onDone()
  } catch(e:any){ setErr(e.message) } }
  const tabs: [typeof mode, string][] = [['login','Login Operator'],['register','Daftar Operator'],['class','Login Guru']]
  return <main style={{minHeight:'100vh',display:'flex',alignItems:'center',justifyContent:'center',padding:16,background:'#fafafa'}}>
    <div style={{width:'100%',maxWidth:420,minHeight:440,border:'1px solid #d0d0d0',background:'#fff',padding:24,fontSize:13}}>
      <div style={{marginBottom:20,textAlign:'center'}}>
        <h1 style={{margin:0,fontSize:22}}>E-Rapor</h1>
        <p style={{margin:'4px 0 0',color:'#555',fontSize:13}}>Sistem pengelolaan nilai dan rapor sekolah.</p>
      </div>
      <div style={{display:'flex',gap:0,borderBottom:'1px solid #d0d0d0',marginBottom:16}}>
        {tabs.map(([id,label]) => (
          <button key={id} type="button" onClick={()=>setMode(id)} style={{
            flex:1, textAlign:'center', padding:'8px 6px', border:'1px solid #d0d0d0', borderBottom: mode===id ? '1px solid #fff' : '1px solid #d0d0d0',
            marginBottom:-1, background: mode===id ? '#fff' : '#f3f3f3', fontWeight: mode===id ? 600 : 400, cursor:'pointer', fontSize:12, whiteSpace:'nowrap'
          }}>{label}</button>
        ))}
      </div>
      {err && err !== 'Kode lisensi tidak valid' && err !== 'Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' && err !== 'Sekolah tidak terdaftar / NPSN tidak ditemukan' && err !== 'Isi NPSN dulu.' && <div style={{marginBottom:12,padding:'8px 10px',border:'1px solid #d99',background:'#fff5f5',color:'#a00',fontSize:13}}>{err}</div>}
      <form onSubmit={submit}>
        {mode==='register' && <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:'0 10px'}}>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Kode Lisensi {err==='Kode lisensi tidak valid' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Tidak valid!</span>}</span><input value={f.licenseCode||''} onChange={e=>{set('licenseCode',e.target.value); if(err==='Kode lisensi tidak valid') setErr('')}} required placeholder="RAPOR-DEMO-2026"/></label>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>NPSN {npsnFound && !['Sekolah dengan NPSN ini sudah terdaftar. Silakan login.','Sekolah tidak terdaftar / NPSN tidak ditemukan','Isi NPSN dulu.'].includes(err) && <span style={{color:'#0a7',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Valid!</span>}{err==='Isi NPSN dulu.' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Isi NPSN dulu.</span>}{err==='Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Sudah terdaftar!</span>}{err==='Sekolah tidak terdaftar / NPSN tidak ditemukan' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN tidak ditemukan!</span>}</span>
            <div style={{display:'flex',gap:6,alignItems:'stretch',marginTop:4}}>
              <input style={{flex:1,minWidth:0,marginTop:0,maxWidth:'none'}} value={f.npsn||''} onChange={e=>{set('npsn',e.target.value); setNpsnFound(false); if(err==='Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' || err==='Sekolah tidak terdaftar / NPSN tidak ditemukan' || err==='Isi NPSN dulu.') setErr('')}} required placeholder="NPSN"/>
              <button type="button" onClick={lookupNpsn} disabled={looking} style={{whiteSpace:'nowrap',minWidth:64,padding:'5px 8px'}}>{looking?'Mengecek...':'Cek'}</button>
            </div>
          </label>
        </div>}
        {mode==='register' && <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:'0 10px'}}>
          <label>Nama Sekolah<input value={f.schoolName||''} onChange={e=>set('schoolName',e.target.value)} placeholder="Nama sekolah"/></label>
          <label>Nama Operator<input value={f.name||''} onChange={e=>set('name',e.target.value)} required placeholder="Nama operator"/></label>
        </div>}
        {mode!=='class' && <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:'0 10px'}}>
          <label>Email<input type="email" value={f.email||''} onChange={e=>set('email',e.target.value)} required placeholder="user@gmail.com"/></label>
          <label>Password
            <div style={{position:'relative',marginTop:4}}>
              <input type={showPw?'text':'password'} value={f.password||''} onChange={e=>set('password',e.target.value)} required placeholder="Masukkan password" style={{paddingRight:34,marginTop:0}}/>
              <button type="button" onClick={()=>setShowPw(v=>!v)} aria-label={showPw?'Sembunyikan password':'Tampilkan password'} style={{position:'absolute',right:6,top:'50%',transform:'translateY(-50%)',border:0,background:'transparent',padding:2,cursor:'pointer',color:'#555',lineHeight:0}}>
                {showPw
                  ? <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                  : <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>}
              </button>
            </div>
          </label>
        </div>}
        {mode==='class' && <label>Token Kelas<input value={f.token||''} onChange={e=>set('token',e.target.value)} required placeholder="Masukkan token dari operator sekolah"/></label>}
        <div style={{marginTop:14}}>
          <button type="submit" style={{width:'100%',padding:'8px 12px'}}>{mode==='class' ? 'Masuk Kelas' : (mode==='login' ? 'Masuk' : 'Daftar')}</button>
        </div>
      </form>
      {mode==='register' && <p style={{marginTop:12}}><small style={{color:'#555',display:'inline-flex',alignItems:'center',gap:6}}>Kode lisensi demo: <code>RAPOR-DEMO-2026</code>
        <button type="button" onClick={async()=>{ try { await navigator.clipboard.writeText('RAPOR-DEMO-2026') } catch { const t=document.createElement('textarea'); t.value='RAPOR-DEMO-2026'; document.body.appendChild(t); t.select(); document.execCommand('copy'); document.body.removeChild(t) } setCopied(true); setTimeout(()=>setCopied(false),1500) }} aria-label="Salin kode lisensi" title="Salin" style={{border:0,background:'transparent',padding:2,cursor:'pointer',color:'#555',lineHeight:0,display:'inline-flex',alignItems:'center',flex:'0 0 auto'}}>
          <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>
        </button>
        {copied && <span style={{color:'#0a7',flex:'0 0 auto',fontStyle:'italic'}}>Disalin!</span>}
      </small></p>}
      {mode==='class' && <p style={{marginTop:12}}><small style={{color:'#555'}}>Guru tidak perlu daftar. Minta token kelas ke Operator Sekolah.</small></p>}
    </div>
  </main>
}

function SchoolForm({ school, onSaved }: any) {
  const [f,setF]=useState<any>(school||{})
  useEffect(()=>setF(school||{}),[school])
  const set=(k:string,v:string)=>setF((s:any)=>({...s,[k]:v}))
  const fields: [string,string][] = [
    ['npsn','NPSN'],['name','Nama Sekolah'],['email','Email'],['address','Alamat'],
    ['village','Desa/Kelurahan'],['district','Kecamatan'],['regency','Kabupaten/Kota'],
    ['principalName','Nama Kepala Sekolah'],['principalNip','NIP Kepala Sekolah'],
  ]
  return <form onSubmit={async(e)=>{e.preventDefault(); await api('/api/school',{method:'PUT',body:JSON.stringify(f)}); onSaved()}}>
    <h2>Identitas Sekolah</h2>
    <div style={{display:'grid',gridTemplateColumns:'repeat(auto-fit, minmax(260px, 1fr))',gap:'0 16px',maxWidth:900}}>
      {fields.map(([k,label])=>(
        <label key={k}>{label}
          <input value={f[k]||''} onChange={e=>set(k,e.target.value)} />
        </label>
      ))}
    </div>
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
















































