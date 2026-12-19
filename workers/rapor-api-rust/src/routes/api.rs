use worker::*;
use serde::{Deserialize, Serialize};
use crate::http::{json_response, json_error, html_response, get_cookie, with_set_cookie, query_param, now_iso, now_ms};
use crate::auth::{hash_password, verify_password, session_cookie, clear_session_cookie, new_id};
use crate::db;

#[derive(Deserialize)]
struct AnyBody(serde_json::Value);
fn body_val(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}
fn body_val_opt(v: &serde_json::Value, key: &str) -> Option<String> {
    let s = body_val(v, key);
    if s.is_empty() { None } else { Some(s) }
}
fn body_num(v: &serde_json::Value, key: &str, def: i64) -> i64 {
    match v.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(def),
        Some(serde_json::Value::String(s)) => s.parse().unwrap_or(def),
        _ => def,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionUser {
    id: String,
    school_id: String,
    role: String,
    name: String,
    email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    class_id: Option<String>,
}

#[derive(Deserialize)]
struct SessionRow { id: String, user_id: Option<String>, class_id: Option<String>, expires_at: String }
#[derive(Deserialize)]
struct UserRow { id: String, school_id: String, role: String, name: String, email: String, password_hash: String }
#[derive(Deserialize)]
struct ClassRow { id: String, school_id: String, school_year_id: String, rombel: String, grade_level: String, phase: String, token: String }
#[derive(Deserialize, Serialize, Clone)]
struct SchoolRow { id: String, name: Option<String>, npsn: Option<String>, email: Option<String>, address: Option<String>, village: Option<String>, district: Option<String>, regency: Option<String>, principal_name: Option<String>, principal_nip: Option<String>, license_code: Option<String>, status: String, created_at: String }

fn internal_id(prefix: &str, id: &str) -> String { format!("{}:{}", prefix, id) }

async fn get_user(req: &Request, env: &Env) -> Result<Option<SessionUser>> {
    let Some(sid) = get_cookie(req, "sid") else { return Ok(None); };
    let d1 = db::db(env)?;
    let sess: Option<SessionRow> = db::first(d1.prepare("SELECT id, user_id, class_id, expires_at FROM sessions WHERE id = ?1").bind(&[sid.into()])?).await?;
    let Some(sess) = sess else { return Ok(None); };
    // expiry check
    let exp_ms = js_sys::Date::parse(&sess.expires_at);
    if exp_ms.is_nan() || exp_ms < now_ms() { return Ok(None); }
    if let Some(uid) = sess.user_id {
        let u: Option<UserRow> = db::first(d1.prepare("SELECT id, school_id, role, name, email, password_hash FROM users WHERE id = ?1").bind(&[uid.into()])?).await?;
        return Ok(u.map(|u| SessionUser { id: u.id, school_id: u.school_id, role: u.role, name: u.name, email: u.email, class_id: None }));
    }
    if let Some(cid) = sess.class_id {
        let c: Option<ClassRow> = db::first(d1.prepare("SELECT id, school_id, school_year_id, rombel, grade_level, phase, token FROM classes WHERE id = ?1").bind(&[cid.clone().into()])?).await?;
        return Ok(c.map(|c| SessionUser { id: internal_id("class", &c.id), school_id: c.school_id, role: "teacher".to_string(), name: format!("Wali Kelas {}", c.rombel), email: "".to_string(), class_id: Some(c.id) }));
    }
    Ok(None)
}

fn need_user(u: &Option<SessionUser>) -> std::result::Result<&SessionUser, Response> {
    u.as_ref().ok_or_else(|| json_error("Unauthorized", 401).unwrap())
}
fn need_admin(u: &Option<SessionUser>) -> std::result::Result<&SessionUser, Response> {
    let user = need_user(u)?;
    if user.role != "admin" { return Err(json_error("Forbidden", 403).unwrap()); }
    Ok(user)
}
fn assert_class_access(u: &SessionUser, class_id: &str) -> std::result::Result<(), Response> {
    if let Some(cid) = &u.class_id {
        if cid != class_id { return Err(json_error("Forbidden", 403).unwrap()); }
    }
    Ok(())
}
fn phase_of(grade: &str) -> &'static str {
    match grade.to_uppercase().as_str() {
        "I"|"II"|"1"|"2" => "A",
        "III"|"IV"|"3"|"4" => "B",
        "V"|"VI"|"5"|"6" => "C",
        _ => "C",
    }
}
fn to_roman(g: &str) -> String {
    match g.trim().to_uppercase().as_str() {
        "1" => "I".into(), "2" => "II".into(), "3" => "III".into(), "4" => "IV".into(), "5" => "V".into(), "6" => "VI".into(),
        other => other.to_uppercase(),
    }
}
fn rand_token() -> String {
    let mut b = [0u8; 4];
    getrandom::getrandom(&mut b).ok();
    hex::encode(b)[..6].to_uppercase()
}
fn normalize_license_codes(env: &Env) -> Vec<String> {
    env.var("LICENSE_CODES").ok().map(|v| v.to_string()).unwrap_or_else(|| "RAPOR-DEMO-2026".to_string())
        .split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}
async fn read_json(req: &mut Request) -> Result<serde_json::Value> {
    let v: serde_json::Value = req.json().await.unwrap_or(serde_json::json!({}));
    Ok(v)
}

pub async fn health(_req: Request, _ctx: RouteContext<()>) -> Result<Response> {
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn me(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let Some(user) = user else { return json_response(&serde_json::json!({"user": null}), 401); };
    let d1 = db::db(&ctx.env)?;
    let school: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM schools WHERE id = ?1").bind(&[user.school_id.clone().into()])?).await?;
    let class: Option<serde_json::Value> = if let Some(cid) = &user.class_id {
        db::first(d1.prepare("SELECT * FROM classes WHERE id = ?1").bind(&[cid.clone().into()])?).await?
    } else { None };
    json_response(&serde_json::json!({"user": user, "school": school, "class": class}), 200)
}

pub async fn register_admin(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let body = read_json(&mut req).await?;
    let codes = normalize_license_codes(&ctx.env);
    let license_code = body_val(&body, "licenseCode");
    if !codes.contains(&license_code) { return json_error("Kode lisensi tidak valid", 400); }
    let npsn = body_val(&body, "npsn");
    if npsn.is_empty() { return json_error("NPSN wajib", 400); }
    let d1 = db::db(&ctx.env)?;
    let exists: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM schools WHERE npsn = ?1").bind(&[npsn.clone().into()])?).await?;
    if exists.is_some() { return json_error("Sekolah dengan NPSN ini sudah terdaftar. Silakan login.", 409); }
    let now = now_iso();
    let school_id = new_id();
    let user_id = new_id();
    let session_id = new_id();
    let email = body_val_opt(&body, "email").unwrap_or_else(|| format!("{}@npsn.local", npsn.to_lowercase()));
    let name = body_val_opt(&body, "name").unwrap_or_else(|| "Operator".to_string());
    let school_name = body_val_opt(&body, "schoolName").unwrap_or_else(|| "Sekolah".to_string());
    let password = body_val(&body, "password");
    let pass_hash = hash_password(&password);
    let school_email = body_val_opt(&body, "schoolEmail");
    let address = body_val_opt(&body, "address");
    let village = body_val_opt(&body, "village");
    let district = body_val_opt(&body, "district");
    let regency = body_val_opt(&body, "regency");
    let nip = body_val_opt(&body, "nip");
    db::run(d1.prepare("INSERT INTO schools (id,name,npsn,email,address,village,district,regency,principal_name,principal_nip,license_code,status,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,NULL,NULL,?9,'active',?10)")
        .bind(&[school_id.clone().into(), school_name.into(), npsn.clone().into(), school_email.into(), address.into(), village.into(), district.into(), regency.into(), license_code.into(), now.clone().into()])?).await?;
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("INSERT INTO users (id,school_id,role,name,email,password_hash,nip,created_at) VALUES (?1,?2,'admin',?3,?4,?5,?6,?7)")
        .bind(&[user_id.clone().into(), school_id.into(), name.into(), email.into(), pass_hash.into(), nip.into(), now.clone().into()])?).await?;
    let d1 = db::db(&ctx.env)?;
    let expires = js_sys::Date::new_0();
    let expires_ms = expires.get_time() + 7.0 * 86400000.0;
    let expires_iso = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(expires_ms)).to_iso_string().as_string().unwrap_or(now);
    db::run(d1.prepare("INSERT INTO sessions (id,user_id,class_id,expires_at) VALUES (?1,?2,NULL,?3)")
        .bind(&[session_id.clone().into(), user_id.into(), expires_iso.into()])?).await?;
    let resp = json_response(&serde_json::json!({"ok": true}), 200)?;
    with_set_cookie(resp, &session_cookie(&session_id, 7 * 86400))
}

pub async fn class_login(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let body = read_json(&mut req).await?;
    let token = body_val(&body, "token").to_uppercase();
    if token.is_empty() { return json_error("Token kelas wajib diisi", 400); }
    let d1 = db::db(&ctx.env)?;
    let cls: Option<ClassRow> = db::first(d1.prepare("SELECT id,school_id,school_year_id,rombel,grade_level,phase,token FROM classes WHERE token = ?1").bind(&[token.into()])?).await?;
    let Some(cls) = cls else { return json_error("Token kelas tidak ditemukan. Minta token ke Admin Sekolah.", 404); };
    let session_id = new_id();
    let expires_ms = js_sys::Date::now() + 30.0 * 86400000.0;
    let expires_iso = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(expires_ms)).to_iso_string().as_string().unwrap_or_else(now_iso);
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("INSERT INTO sessions (id,user_id,class_id,expires_at) VALUES (?1,NULL,?2,?3)")
        .bind(&[session_id.clone().into(), cls.id.clone().into(), expires_iso.into()])?).await?;
    let resp = json_response(&serde_json::json!({"ok": true, "class": {"id": cls.id, "rombel": cls.rombel, "gradeLevel": cls.grade_level}}), 200)?;
    with_set_cookie(resp, &session_cookie(&session_id, 30 * 86400))
}

pub async fn login(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    let npsn = body_val(&body, "npsn");
    let password = body_val(&body, "password");
    let user: Option<UserRow> = if !npsn.is_empty() {
        let school: Option<SchoolRow> = db::first(d1.prepare("SELECT * FROM schools WHERE npsn = ?1").bind(&[npsn.into()])?).await?;
        if let Some(school) = school {
            let d1 = db::db(&ctx.env)?;
            db::first(d1.prepare("SELECT id,school_id,role,name,email,password_hash FROM users WHERE school_id = ?1 AND role = 'admin' LIMIT 1").bind(&[school.id.into()])?).await?
        } else { None }
    } else {
        let email = body_val(&body, "email");
        if email.is_empty() { None } else {
            db::first(d1.prepare("SELECT id,school_id,role,name,email,password_hash FROM users WHERE email = ?1").bind(&[email.into()])?).await?
        }
    };
    let Some(user) = user else { return json_error("NPSN/password salah", 401); };
    if !verify_password(&password, &user.password_hash) { return json_error("NPSN/password salah", 401); }
    let session_id = new_id();
    let expires_ms = js_sys::Date::now() + 7.0 * 86400000.0;
    let expires_iso = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(expires_ms)).to_iso_string().as_string().unwrap_or_else(now_iso);
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("INSERT INTO sessions (id,user_id,class_id,expires_at) VALUES (?1,?2,NULL,?3)")
        .bind(&[session_id.clone().into(), user.id.into(), expires_iso.into()])?).await?;
    let resp = json_response(&serde_json::json!({"ok": true}), 200)?;
    with_set_cookie(resp, &session_cookie(&session_id, 7 * 86400))
}

pub async fn reset_password(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let body = read_json(&mut req).await?;
    let npsn = body_val(&body, "npsn");
    let license_code = body_val(&body, "licenseCode");
    let new_password = body_val(&body, "newPassword");
    if npsn.is_empty() || license_code.is_empty() || new_password.is_empty() {
        return json_error("NPSN, kode lisensi, dan password baru wajib diisi", 400);
    }
    let d1 = db::db(&ctx.env)?;
    let school: Option<SchoolRow> = db::first(d1.prepare("SELECT * FROM schools WHERE npsn = ?1").bind(&[npsn.into()])?).await?;
    let Some(school) = school else { return json_error("NPSN tidak ditemukan", 404); };
    if school.license_code.unwrap_or_default() != license_code { return json_error("Kode lisensi tidak valid", 400); }
    let d1 = db::db(&ctx.env)?;
    let user: Option<UserRow> = db::first(d1.prepare("SELECT id,school_id,role,name,email,password_hash FROM users WHERE school_id = ?1 AND role='admin' LIMIT 1").bind(&[school.id.into()])?).await?;
    let Some(user) = user else { return json_error("Akun operator tidak ditemukan", 404); };
    let pass_hash = hash_password(&new_password);
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("UPDATE users SET password_hash = ?1 WHERE id = ?2").bind(&[pass_hash.into(), user.id.into()])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn logout(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if let Some(sid) = get_cookie(&req, "sid") {
        let d1 = db::db(&ctx.env)?;
        let _ = db::run(d1.prepare("DELETE FROM sessions WHERE id = ?1").bind(&[sid.into()])?).await;
    }
    let resp = json_response(&serde_json::json!({"ok": true}), 200)?;
    with_set_cookie(resp, &clear_session_cookie())
}

fn js_opt(v: Option<String>) -> wasm_bindgen::JsValue {
    match v { Some(s) => wasm_bindgen::JsValue::from_str(&s), None => wasm_bindgen::JsValue::NULL }
}
fn js_str(v: String) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_str(&v) }
fn js_bool(v: bool) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_bool(v) }
fn js_num(v: i64) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_f64(v as f64) }
fn js_null() -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::NULL }

pub async fn school_lookup(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let npsn = query_param(&req, "npsn").unwrap_or_default().trim().to_string();
    let license_code = query_param(&req, "licenseCode").unwrap_or_default().trim().to_string();
    if !license_code.is_empty() {
        let codes = normalize_license_codes(&ctx.env);
        if !codes.contains(&license_code) { return json_error("Kode lisensi tidak valid", 400); }
    }
    if npsn.is_empty() { return json_error("NPSN wajib", 400); }
    let d1 = db::db(&ctx.env)?;
    let existing: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM schools WHERE npsn = ?1").bind(&[js_str(npsn.clone())])?).await?;
    if existing.is_some() { return json_error("Sekolah dengan NPSN ini sudah terdaftar. Silakan login.", 409); }
    let url = format!("https://api.data.belajar.id/data-portal-backend/v1/master-data/satuan-pendidikan/details/{}", urlencoding::encode(&npsn));
    let mut resp = Fetch::Url(Url::parse(&url)?).send().await?;
    if resp.status_code() != 200 {
        return json_error("Sekolah tidak terdaftar / NPSN tidak ditemukan", 404);
    }
    let data: serde_json::Value = resp.json().await?;
    let s = data.get("satuanPendidikan").or_else(|| data.get("data").and_then(|d| d.get("satuanPendidikan")));
    let Some(s) = s else { return json_error("Sekolah tidak terdaftar / NPSN tidak ditemukan", 404); };
    let nama = s.get("nama").and_then(|v| v.as_str()).unwrap_or("");
    if nama.is_empty() { return json_error("Sekolah tidak terdaftar / NPSN tidak ditemukan", 404); }
    json_response(&serde_json::json!({
        "name": nama,
        "npsn": s.get("npsn").and_then(|v| v.as_str()).unwrap_or(&npsn),
        "email": s.get("email").and_then(|v| v.as_str()).unwrap_or(""),
        "address": s.get("alamatJalan").and_then(|v| v.as_str()).unwrap_or(""),
        "village": s.get("namaDesaDagri").and_then(|v| v.as_str()).or_else(|| s.get("namaDesa").and_then(|v| v.as_str())).unwrap_or(""),
        "district": s.get("namaKecamatanDagri").and_then(|v| v.as_str()).or_else(|| s.get("namaKecamatan").and_then(|v| v.as_str())).unwrap_or(""),
        "regency": s.get("namaKabupatenDagri").and_then(|v| v.as_str()).or_else(|| s.get("namaKabupaten").and_then(|v| v.as_str())).unwrap_or(""),
    }), 200)
}

pub async fn update_school(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_admin(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("UPDATE schools SET name=?1,npsn=?2,email=?3,address=?4,village=?5,district=?6,regency=?7,principal_name=?8,principal_nip=?9 WHERE id=?10")
        .bind(&[
            js_opt(body_val_opt(&body, "name")),
            js_opt(body_val_opt(&body, "npsn")),
            js_opt(body_val_opt(&body, "email")),
            js_opt(body_val_opt(&body, "address")),
            js_opt(body_val_opt(&body, "village")),
            js_opt(body_val_opt(&body, "district")),
            js_opt(body_val_opt(&body, "regency")),
            js_opt(body_val_opt(&body, "principalName")),
            js_opt(body_val_opt(&body, "principalNip")),
            js_str(user.school_id),
        ])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn create_school_year(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_admin(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let body = read_json(&mut req).await?;
    let label = body_val(&body, "label");
    if label.is_empty() { return json_error("Tahun ajaran wajib diisi", 400); }
    let d1 = db::db(&ctx.env)?;
    let exists: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM school_years WHERE school_id=?1 AND label=?2 LIMIT 1").bind(&[js_str(user.school_id.clone()), js_str(label.clone())])?).await?;
    if exists.is_some() { return json_error("Tahun ajaran sudah ada", 400); }
    let id = new_id();
    db::run(d1.prepare("INSERT INTO school_years (id,school_id,label,active) VALUES (?1,?2,?3,1)").bind(&[js_str(id.clone()), js_str(user.school_id.clone()), js_str(label)])?).await?;
    for name in ["Ganjil","Genap"] {
        let sem_id = new_id();
        let rd = if name == "Ganjil" { body_val_opt(&body, "ganjilReportDate") } else { body_val_opt(&body, "genapReportDate") };
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("INSERT INTO semesters (id,school_year_id,name,report_date) VALUES (?1,?2,?3,?4)").bind(&[js_str(sem_id), js_str(id.clone()), js_str(name.to_string()), js_opt(rd)])?).await?;
    }
    json_response(&serde_json::json!({"ok": true, "id": id}), 200)
}

pub async fn list_school_years(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let d1 = db::db(&ctx.env)?;
    let years: Vec<serde_json::Value> = db::all(d1.prepare("SELECT * FROM school_years WHERE school_id=?1").bind(&[js_str(user.school_id.clone())])?).await?;
    let mut sems: Vec<serde_json::Value> = vec![];
    if !years.is_empty() {
        let ids: Vec<String> = years.iter().filter_map(|y| y.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        if !ids.is_empty() {
            let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{}", i)).collect();
            let sql = format!("SELECT * FROM semesters WHERE school_year_id IN ({})", placeholders.join(","));
            let binds: Vec<wasm_bindgen::JsValue> = ids.into_iter().map(js_str).collect();
            let d1 = db::db(&ctx.env)?;
            sems = db::all(d1.prepare(&sql).bind(&binds)?).await?;
        }
    }
    json_response(&serde_json::json!({"years": years, "semesters": sems}), 200)
}

async fn batch_delete(d1: &worker::d1::D1Database, table: &str, col: &str, ids: &[String]) -> Result<()> {
    if ids.is_empty() { return Ok(()); }
    for chunk in ids.chunks(80) {
        let placeholders: Vec<String> = (1..=chunk.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!("DELETE FROM {} WHERE {} IN ({})", table, col, placeholders.join(","));
        let binds: Vec<wasm_bindgen::JsValue> = chunk.iter().cloned().map(js_str).collect();
        let stmt = d1.prepare(&sql).bind(&binds)?;
        stmt.run().await?;
    }
    Ok(())
}

pub async fn delete_school_year(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_admin(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let sy: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM school_years WHERE id=?1 AND school_id=?2 LIMIT 1").bind(&[js_str(id.clone()), js_str(user.school_id.clone())])?).await?;
    if sy.is_none() { return json_error("Tahun ajaran tidak ditemukan", 404); }
    let cls: Vec<serde_json::Value> = db::all(d1.prepare("SELECT id FROM classes WHERE school_year_id=?1 AND school_id=?2").bind(&[js_str(id.clone()), js_str(user.school_id.clone())])?).await?;
    let class_ids: Vec<String> = cls.iter().filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
    let sems: Vec<serde_json::Value> = db::all(d1.prepare("SELECT id FROM semesters WHERE school_year_id=?1").bind(&[js_str(id.clone())])?).await?;
    let sem_ids: Vec<String> = sems.iter().filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
    if !class_ids.is_empty() {
        let placeholders: Vec<String> = (1..=class_ids.len()).map(|i| format!("?{}", i)).collect();
        let binds: Vec<wasm_bindgen::JsValue> = class_ids.iter().cloned().map(js_str).collect();
        let sql = format!("SELECT id FROM class_students WHERE class_id IN ({})", placeholders.join(","));
        let d1 = db::db(&ctx.env)?;
        let cs_rows: Vec<serde_json::Value> = db::all(d1.prepare(&sql).bind(&binds)?).await?;
        let cs_ids: Vec<String> = cs_rows.iter().filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        let d1 = db::db(&ctx.env)?;
        batch_delete(&d1, "report_notes", "class_student_id", &cs_ids).await?;
        batch_delete(&d1, "grades", "class_student_id", &cs_ids).await?;
        batch_delete(&d1, "class_tps", "class_id", &class_ids).await?;
        batch_delete(&d1, "class_subjects", "class_id", &class_ids).await?;
        batch_delete(&d1, "class_teachers", "class_id", &class_ids).await?;
        batch_delete(&d1, "class_students", "class_id", &class_ids).await?;
        batch_delete(&d1, "sessions", "class_id", &class_ids).await?;
        batch_delete(&d1, "classes", "id", &class_ids).await?;
    }
    let d1 = db::db(&ctx.env)?;
    batch_delete(&d1, "semesters", "id", &sem_ids).await?;
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("DELETE FROM students WHERE school_id=?1 AND school_year_id=?2").bind(&[js_str(user.school_id.clone()), js_str(id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("DELETE FROM school_years WHERE id=?1").bind(&[js_str(id)])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}
pub async fn list_classes(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let d1 = db::db(&ctx.env)?;
    let cls: Vec<serde_json::Value> = if let Some(cid) = &user.class_id {
        db::all(d1.prepare("SELECT * FROM classes WHERE school_id=?1 AND id=?2").bind(&[js_str(user.school_id.clone()), js_str(cid.clone())])?).await?
    } else if user.role == "admin" {
        db::all(d1.prepare("SELECT * FROM classes WHERE school_id=?1").bind(&[js_str(user.school_id.clone())])?).await?
    } else {
        let mine: Vec<serde_json::Value> = db::all(d1.prepare("SELECT class_id FROM class_teachers WHERE user_id=?1").bind(&[js_str(user.id.clone())])?).await?;
        let ids: Vec<String> = mine.iter().filter_map(|r| r.get("class_id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        if ids.is_empty() { vec![] } else {
            let mut placeholders = vec!["?1".to_string()];
            let mut binds: Vec<wasm_bindgen::JsValue> = vec![js_str(user.school_id.clone())];
            for (i, idv) in ids.iter().enumerate() { placeholders.push(format!("?{}", i+2)); binds.push(js_str(idv.clone())); }
            let sql = format!("SELECT * FROM classes WHERE school_id=?1 AND id IN ({})", placeholders[1..].join(","));
            let d1 = db::db(&ctx.env)?; db::all(d1.prepare(&sql).bind(&binds)?).await?
        }
    };
    json_response(&serde_json::json!({"classes": cls}), 200)
}

pub async fn claim_class(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let body = read_json(&mut req).await?;
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<ClassRow> = db::first(d1.prepare("SELECT id,school_id,school_year_id,rombel,grade_level,phase,token FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Kelas tidak ditemukan", 404); };
    let token = body_val(&body, "token").to_uppercase();
    if token != cls.token.to_uppercase() { return json_error("Token salah", 400); }
    let d1 = db::db(&ctx.env)?;
    let exists: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM class_teachers WHERE class_id=?1 AND user_id=?2 LIMIT 1").bind(&[js_str(cls.id.clone()), js_str(user.id.clone())])?).await?;
    if exists.is_none() {
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("INSERT INTO class_teachers (id,class_id,user_id,is_homeroom) VALUES (?1,?2,?3,1)").bind(&[js_str(new_id()), js_str(cls.id), js_str(user.id)])?).await?;
    }
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn list_students(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let rows: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, cs.absent_s, cs.absent_i, cs.absent_a, cs.status as cs_status, s.* FROM class_students cs INNER JOIN students s ON s.id = cs.student_id WHERE cs.class_id=?1 AND cs.status='aktif'").bind(&[js_str(class_id)])?).await?;
    let students: Vec<serde_json::Value> = rows.into_iter().map(|mut r| {
        if let Some(obj) = r.as_object_mut() {
            if let Some(id) = obj.get("class_student_id").cloned() { obj.insert("classStudentId".to_string(), id); }
            if let Some(v) = obj.get("absent_s").cloned() { obj.insert("absentS".to_string(), v); }
            if let Some(v) = obj.get("absent_i").cloned() { obj.insert("absentI".to_string(), v); }
            if let Some(v) = obj.get("absent_a").cloned() { obj.insert("absentA".to_string(), v); }
            if let Some(v) = obj.get("cs_status").cloned() { obj.insert("status".to_string(), v); }
        }
        r
    }).collect();
    json_response(&serde_json::json!({"class": cls, "students": students}), 200)
}

pub async fn update_student_status(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    let row: Option<serde_json::Value> = db::first(d1.prepare("SELECT cs.id, cs.class_id FROM class_students cs WHERE cs.id=?1").bind(&[js_str(id.clone())])?).await?;
    let Some(row) = row else { return json_error("Not found", 404); };
    let class_id = row.get("class_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Forbidden", 403); }
    let status = body_val(&body, "status");
    let status = if ["aktif","mutasi","keluar","lulus"].contains(&status.as_str()) { status } else { "aktif".to_string() };
    let left_at = if status == "aktif" { js_null() } else { js_str(now_iso()) };
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("UPDATE class_students SET status=?1, left_at=?2 WHERE id=?3").bind(&[js_str(status), left_at, js_str(id)])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}
