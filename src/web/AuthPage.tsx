import { useState } from 'react'
import { api } from './api'

type Props = {
  onDone: () => void
  title?: string
  subtitle?: string
}

export function AuthPage({ onDone, title = 'E-Rapor', subtitle = 'Sistem pengelolaan nilai dan rapor sekolah.' }: Props) {
  const [mode, setMode] = useState<'login'|'register'|'class'|'reset'>('login')
  const [f, setF] = useState<any>({})
  const [err, setErr] = useState('')
  const [showPw, setShowPw] = useState(false)
  const [copied, setCopied] = useState(false)
  const [okMsg, setOkMsg] = useState('')
  const set = (k:string,v:string)=>setF((s:any)=>({...s,[k]:v}))
  async function submit(e:any){ e.preventDefault(); setErr(''); setOkMsg(''); try {
    if(mode==='login') await api('/api/auth/login',{method:'POST',body:JSON.stringify({npsn:f.npsn,password:f.password})})
    else if(mode==='register') {
      const npsn = (f.npsn||'').trim()
      const data:any = await api(`/api/school-lookup?npsn=${encodeURIComponent(npsn)}&licenseCode=${encodeURIComponent(f.licenseCode||'')}`)
      const payload = { ...f, npsn: data.npsn || npsn, schoolName: data.name || f.schoolName, schoolEmail: data.email || f.schoolEmail, address: data.address || f.address, village: data.village || f.village, district: data.district || f.district, regency: data.regency || f.regency }
      setF((s:any)=>({ ...s, ...payload }))
      await api('/api/auth/register-admin',{method:'POST',body:JSON.stringify({password:payload.password,licenseCode:payload.licenseCode,schoolName:payload.schoolName,npsn:payload.npsn,schoolEmail:payload.schoolEmail,address:payload.address,village:payload.village,district:payload.district,regency:payload.regency})})
    }
    else if(mode==='reset') { await api('/api/auth/reset-password',{method:'POST',body:JSON.stringify({npsn:f.npsn,licenseCode:f.licenseCode,newPassword:f.password})}); setOkMsg('Password berhasil direset. Silakan login.'); setMode('login'); setF((s:any)=>({npsn:s.npsn})); return }
    else await api('/api/auth/class-login',{method:'POST',body:JSON.stringify({token:f.token})})
    onDone()
  } catch(e:any){ setErr(e.message) } }
  const tabs: [typeof mode, string][] = [['login','Login Operator'],['class','Login Guru']]
  const npsnErrors = ['Sekolah dengan NPSN ini sudah terdaftar. Silakan login.','Sekolah tidak terdaftar / NPSN tidak ditemukan','Isi NPSN dulu.','NPSN tidak ditemukan']
  const pwInline = err==='NPSN/password salah'
  const licenseInline = err==='Kode lisensi tidak valid'
  const npsnInline = npsnErrors.includes(err)
  const generalErr = err && !licenseInline && !npsnInline && !pwInline
  return <main style={{minHeight:'100vh',display:'flex',alignItems:'center',justifyContent:'center',padding:16,background:'#fafafa'}}>
    <div style={{width:'100%',maxWidth:420,minHeight:440,border:'1px solid #d0d0d0',background:'#fff',padding:24,fontSize:13}}>
      <div style={{marginBottom:20,textAlign:'center'}}>
        <h1 style={{margin:0,fontSize:22}}>{title}</h1>
        <p style={{margin:'4px 0 0',color:'#555',fontSize:13}}>{subtitle}</p>
      </div>
      <div style={{display:'flex',gap:0,borderBottom:'1px solid #d0d0d0',marginBottom:16}}>
        {tabs.map(([id,label]) => (
          <button key={id} type="button" onClick={()=>{setMode(id); setErr(''); setOkMsg('')}} style={{
            flex:1, textAlign:'center', padding:'8px 6px', border:'1px solid #d0d0d0', borderBottom: (mode===id || (id==='login' && (mode==='register'||mode==='reset'))) ? '1px solid #fff' : '1px solid #d0d0d0',
            marginBottom:-1, background: (mode===id || (id==='login' && (mode==='register'||mode==='reset'))) ? '#fff' : '#f3f3f3', fontWeight: (mode===id || (id==='login' && (mode==='register'||mode==='reset'))) ? 600 : 400, cursor:'pointer', fontSize:12, whiteSpace:'nowrap'
          }}>{label}</button>
        ))}
      </div>
      {(mode==='register' || mode==='reset') && <div style={{marginBottom:12,fontSize:13,fontWeight:600,color:'#333',textAlign:'center'}}>{mode==='register' ? 'Pendaftaran' : 'Reset Password'}</div>}
      {okMsg && <div style={{marginBottom:12,padding:'8px 10px',border:'1px solid #b7d7b7',background:'#f4fbf4',color:'#1a6a1a',fontSize:13}}>{okMsg}</div>}
      {generalErr && <div style={{marginBottom:12,padding:'8px 10px',border:'1px solid #d99',background:'#fff5f5',color:'#a00',fontSize:13}}>{err}</div>}
      <form onSubmit={submit}>
        {mode==='register' && <label><span style={{display:'flex',alignItems:'center',justifyContent:'space-between',gap:8}}><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Kode Lisensi {licenseInline && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Tidak valid!</span>}</span><small style={{color:'#777',display:'inline-flex',alignItems:'center',gap:4,fontWeight:400,position:'relative'}}>Demo: <code>RAPOR-DEMO-2026</code><span style={{position:'relative',display:'inline-flex',alignItems:'center'}}><button type="button" onClick={async()=>{ try { await navigator.clipboard.writeText('RAPOR-DEMO-2026') } catch { const t=document.createElement('textarea'); t.value='RAPOR-DEMO-2026'; document.body.appendChild(t); t.select(); document.execCommand('copy'); document.body.removeChild(t) } setCopied(true); setTimeout(()=>setCopied(false),1500) }} aria-label="Salin kode lisensi" title="Salin" style={{border:0,background:'transparent',padding:0,cursor:'pointer',color:'#555',lineHeight:0,display:'inline-flex',alignItems:'center'}}><svg xmlns="http://www.w3.org/2000/svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg></button>{copied && <span style={{color:'#0a7',fontStyle:'italic',position:'absolute',bottom:'100%',left:'50%',transform:'translateX(-50%)',marginBottom:4,whiteSpace:'nowrap',fontSize:11}}>Disalin!</span>}</span></small></span><input value={f.licenseCode||''} onChange={e=>{set('licenseCode',e.target.value); if(licenseInline) setErr('')}} required placeholder="RAPOR-DEMO-2026"/></label>}
        {mode==='register' && <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:'0 10px'}}>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>NPSN {err==='Isi NPSN dulu.' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Isi NPSN dulu.</span>}{err==='Sekolah dengan NPSN ini sudah terdaftar. Silakan login.' && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Sudah terdaftar!</span>}{(err==='Sekolah tidak terdaftar / NPSN tidak ditemukan' || err==='NPSN tidak ditemukan') && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN tidak ditemukan!</span>}</span>
            <input value={f.npsn||''} onChange={e=>{set('npsn',e.target.value); if(npsnInline) setErr('')}} required placeholder="NPSN"/>
          </label>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Password {pwInline && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN/password salah</span>}</span>
            <div style={{position:'relative',marginTop:4}}>
              <input type={showPw?'text':'password'} value={f.password||''} onChange={e=>{set('password',e.target.value); if(pwInline) setErr('')}} required placeholder="Masukkan password" style={{paddingRight:34,marginTop:0}}/>
              <button type="button" onClick={()=>setShowPw(v=>!v)} aria-label={showPw?'Sembunyikan password':'Tampilkan password'} style={{position:'absolute',right:6,top:'50%',transform:'translateY(-50%)',border:0,background:'transparent',padding:2,cursor:'pointer',color:'#555',lineHeight:0}}>
                {showPw
                  ? <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                  : <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>}
              </button>
            </div>
          </label>
        </div>}
        {mode==='reset' && <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Kode Lisensi {licenseInline && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>Tidak valid!</span>}</span><input value={f.licenseCode||''} onChange={e=>{set('licenseCode',e.target.value); if(licenseInline) setErr('')}} required placeholder="RAPOR-DEMO-2026"/></label>}
        {mode==='login' && <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>NPSN {(err==='NPSN tidak ditemukan') && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN tidak ditemukan!</span>}</span><input value={f.npsn||''} onChange={e=>{set('npsn',e.target.value); if(err==='NPSN tidak ditemukan') setErr('')}} required placeholder="NPSN"/></label>}
        {mode==='login' && <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Password {pwInline && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN/password salah</span>}</span>
          <div style={{position:'relative',marginTop:4}}>
            <input type={showPw?'text':'password'} value={f.password||''} onChange={e=>{set('password',e.target.value); if(pwInline) setErr('')}} required placeholder="Masukkan password" style={{paddingRight:34,marginTop:0}}/>
            <button type="button" onClick={()=>setShowPw(v=>!v)} aria-label={showPw?'Sembunyikan password':'Tampilkan password'} style={{position:'absolute',right:6,top:'50%',transform:'translateY(-50%)',border:0,background:'transparent',padding:2,cursor:'pointer',color:'#555',lineHeight:0}}>
              {showPw
                ? <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                : <svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>}
            </button>
          </div>
        </label>}
        {mode==='reset' && <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:'0 10px'}}>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>NPSN {(err==='NPSN tidak ditemukan') && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN tidak ditemukan!</span>}</span><input value={f.npsn||''} onChange={e=>{set('npsn',e.target.value); if(err==='NPSN tidak ditemukan') setErr('')}} required placeholder="NPSN"/></label>
          <label><span style={{display:'inline-flex',alignItems:'center',gap:8}}>Password Baru {pwInline && <span style={{color:'#c00',fontSize:12,fontWeight:400,fontStyle:'italic'}}>NPSN/password salah</span>}</span>
            <div style={{position:'relative',marginTop:4}}>
              <input type={showPw?'text':'password'} value={f.password||''} onChange={e=>{set('password',e.target.value); if(pwInline) setErr('')}} required placeholder="Password baru" style={{paddingRight:34,marginTop:0}}/>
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
          <button type="submit" style={{width:'100%',padding:'8px 12px'}}>{mode==='class' ? 'Masuk Kelas' : mode==='login' ? 'Masuk' : mode==='register' ? 'Daftar' : 'Reset Password'}</button>
        </div>
      </form>
      {mode==='login' && <div style={{marginTop:10,display:'flex',justifyContent:'space-between',gap:8}}>
        <button type="button" onClick={()=>{setMode('register'); setErr(''); setOkMsg('')}} style={{border:0,background:'transparent',padding:0,color:'#555',cursor:'pointer',textDecoration:'underline',fontSize:12}}>Pendaftaran</button>
        <button type="button" onClick={()=>{setMode('reset'); setErr(''); setOkMsg('')}} style={{border:0,background:'transparent',padding:0,color:'#555',cursor:'pointer',textDecoration:'underline',fontSize:12}}>Lupa password?</button>
      </div>}
      {(mode==='reset' || mode==='register') && <p style={{marginTop:10}}><button type="button" onClick={()=>{setMode('login'); setErr(''); setOkMsg('')}} style={{border:0,background:'transparent',padding:0,color:'#555',cursor:'pointer',textDecoration:'underline',fontSize:12}}>Kembali ke login</button></p>}

      {mode==='class' && <p style={{marginTop:12}}><small style={{color:'#555'}}>Guru tidak perlu daftar. Minta token kelas ke Operator Sekolah.</small></p>}
    </div>
  </main>
}
