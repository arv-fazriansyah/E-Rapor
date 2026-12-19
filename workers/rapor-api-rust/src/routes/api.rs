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
    let raw = env.var("LICENSE_CODES").ok().map(|v| v.to_string()).unwrap_or_default();
    let mut codes: Vec<String> = raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if codes.is_empty() { codes.push("RAPOR-DEMO-2026".to_string()); }
    // always accept built-in demo code
    if !codes.iter().any(|c| c == "RAPOR-DEMO-2026") { codes.push("RAPOR-DEMO-2026".to_string()); }
    codes
}
async fn read_json(req: &mut Request) -> Result<serde_json::Value> {
    let text = req.text().await.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!({}));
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
    if !codes.iter().any(|c| c.eq_ignore_ascii_case(&license_code)) { return json_error("Kode lisensi tidak valid", 400); }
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
        .bind(&[js_str(school_id.clone()), js_str(school_name), js_str(npsn.clone()), js_opt(school_email), js_opt(address), js_opt(village), js_opt(district), js_opt(regency), js_str(license_code.clone()), js_str(now.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("INSERT INTO users (id,school_id,role,name,email,password_hash,nip,created_at) VALUES (?1,?2,'admin',?3,?4,?5,?6,?7)")
        .bind(&[js_str(user_id.clone()), js_str(school_id), js_str(name), js_str(email), js_str(pass_hash), js_opt(nip), js_str(now.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let expires = js_sys::Date::new_0();
    let expires_ms = expires.get_time() + 7.0 * 86400000.0;
    let expires_iso = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(expires_ms)).to_iso_string().as_string().unwrap_or(now);
    db::run(d1.prepare("INSERT INTO sessions (id,user_id,class_id,expires_at) VALUES (?1,?2,NULL,?3)")
        .bind(&[js_str(session_id.clone()), js_str(user_id), js_str(expires_iso)])?).await?;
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

pub async fn list_subjects(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Not found", 404); }
    let rows: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, cs.active, cs.sort_order as cs_sort_order, s.* FROM class_subjects cs INNER JOIN subjects s ON s.id = cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id)])?).await?;
    let subjects: Vec<serde_json::Value> = rows.into_iter().map(|mut r| {
        if let Some(obj) = r.as_object_mut() {
            if let Some(v)=obj.get("class_subject_id").cloned(){ obj.insert("classSubjectId".into(), v); }
            if let Some(v)=obj.get("cs_sort_order").cloned(){ obj.insert("sortOrder".into(), v); }
        }
        r
    }).collect();
    json_response(&serde_json::json!({"subjects": subjects}), 200)
}

pub async fn setup_subjects(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Not found", 404); }
    let kkm = body_num(&body, "kkm", 60);
    let existing: Vec<serde_json::Value> = db::all(d1.prepare("SELECT id FROM class_subjects WHERE class_id=?1").bind(&[js_str(class_id.clone())])?).await?;
    if existing.is_empty() {
        let defaults = ["PAIBP","PKn","B. IND","MTK","IPAS","PJOK","B. ING","SENI RUPA","KKA","B. SUN","PLH"];
        for (i,name) in defaults.iter().enumerate() {
            let sid = new_id();
            let d1 = db::db(&ctx.env)?;
            db::run(d1.prepare("INSERT INTO subjects (id,school_id,name,group_name,sort_order) VALUES (?1,?2,?3,NULL,?4)").bind(&[js_str(sid.clone()), js_str(user.school_id.clone()), js_str(name.to_string()), js_num(i as i64)])?).await?;
            let d1 = db::db(&ctx.env)?;
            db::run(d1.prepare("INSERT INTO class_subjects (id,class_id,subject_id,kkm,active,sort_order) VALUES (?1,?2,?3,?4,1,?5)").bind(&[js_str(new_id()), js_str(class_id.clone()), js_str(sid), js_num(kkm), js_num(i as i64)])?).await?;
        }
    } else {
        for row in existing {
            if let Some(id) = row.get("id").and_then(|v| v.as_str()) {
                let d1 = db::db(&ctx.env)?;
                db::run(d1.prepare("UPDATE class_subjects SET kkm=?1 WHERE id=?2").bind(&[js_num(kkm), js_str(id.to_string())])?).await?;
            }
        }
    }
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn list_grades(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let semester_id = query_param(&req, "semesterId").unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let d1 = db::db(&ctx.env)?;
    let studs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, s.id as student_id, s.name, s.nisn FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.class_id=?1 AND cs.status='aktif'").bind(&[js_str(class_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, cs.active, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let grades_rows: Vec<serde_json::Value> = if !semester_id.is_empty() {
        let d1 = db::db(&ctx.env)?;
        db::all(d1.prepare("SELECT class_student_id, class_subject_id, score FROM grades WHERE semester_id=?1").bind(&[js_str(semester_id.clone())])?).await?
    } else { vec![] };
    let mut grade_map: std::collections::HashMap<String, Option<i64>> = std::collections::HashMap::new();
    for g in &grades_rows {
        let csid = g.get("class_student_id").and_then(|v| v.as_str()).unwrap_or("");
        let subid = g.get("class_subject_id").and_then(|v| v.as_str()).unwrap_or("");
        let score = g.get("score").and_then(|v| v.as_i64());
        grade_map.insert(format!("{}:{}", csid, subid), score);
    }
    let mut rank_rows: Vec<(String, Vec<Option<i64>>)> = vec![];
    let mut rows_out: Vec<serde_json::Value> = vec![];
    for st in &studs {
        let csid = st.get("class_student_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut scores_out: Vec<serde_json::Value> = vec![];
        let mut score_vals: Vec<Option<i64>> = vec![];
        for sub in &subs {
            let subid = sub.get("class_subject_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let score = grade_map.get(&format!("{}:{}", csid, subid)).cloned().unwrap_or(None);
            score_vals.push(score);
            scores_out.push(serde_json::json!({
                "classSubjectId": subid,
                "subjectName": sub.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                "kkm": sub.get("kkm").and_then(|v| v.as_i64()).unwrap_or(60),
                "score": score
            }));
        }
        let total: i64 = score_vals.iter().map(|s| s.unwrap_or(0)).sum();
        rank_rows.push((csid.clone(), score_vals));
        rows_out.push(serde_json::json!({
            "classStudentId": csid,
            "studentId": st.get("student_id").and_then(|v| v.as_str()).unwrap_or(""),
            "name": st.get("name").and_then(|v| v.as_str()).unwrap_or(""),
            "nisn": st.get("nisn").and_then(|v| v.as_str()).unwrap_or(""),
            "scores": scores_out,
            "total": total
        }));
    }
    let ranks = crate::grades::calc_total_rank(&rank_rows);
    for row in rows_out.iter_mut() {
        if let Some(obj) = row.as_object_mut() {
            let id = obj.get("classStudentId").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let rank = ranks.get(&id).map(|r| r.rank);
            obj.insert("rank".into(), match rank { Some(r)=>serde_json::json!(r), None=>serde_json::Value::Null });
        }
    }
    let subjects_out: Vec<serde_json::Value> = subs.iter().map(|s| serde_json::json!({
        "classSubjectId": s.get("class_subject_id").and_then(|v| v.as_str()).unwrap_or(""),
        "name": s.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        "kkm": s.get("kkm").and_then(|v| v.as_i64()).unwrap_or(60),
        "active": s.get("active").and_then(|v| v.as_i64()).unwrap_or(1) == 1
    })).collect();
    json_response(&serde_json::json!({"class": cls, "subjects": subjects_out, "students": rows_out}), 200)
}

pub async fn upsert_grade(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let body = read_json(&mut req).await?;
    let class_student_id = body_val(&body, "classStudentId");
    let class_subject_id = body_val(&body, "classSubjectId");
    let semester_id = body_val(&body, "semesterId");
    let d1 = db::db(&ctx.env)?;
    let cs: Option<serde_json::Value> = db::first(d1.prepare("SELECT id,class_id FROM class_students WHERE id=?1").bind(&[js_str(class_student_id.clone())])?).await?;
    let Some(cs) = cs else { return json_error("Not found", 404); };
    let class_id = cs.get("class_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Forbidden", 403); }
    let score_val = match body.get("score") {
        Some(serde_json::Value::Number(n)) => Some(n.as_i64().unwrap_or(0)),
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => s.trim().parse::<i64>().ok(),
        _ => None,
    };
    let d1 = db::db(&ctx.env)?;
    let existing: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM grades WHERE class_student_id=?1 AND class_subject_id=?2 AND semester_id=?3").bind(&[js_str(class_student_id.clone()), js_str(class_subject_id.clone()), js_str(semester_id.clone())])?).await?;
    if let Some(ex) = existing {
        let id = ex.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("UPDATE grades SET score=?1 WHERE id=?2").bind(&[match score_val { Some(v)=>js_num(v), None=>js_null() }, js_str(id)])?).await?;
    } else {
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("INSERT INTO grades (id,class_student_id,class_subject_id,semester_id,score) VALUES (?1,?2,?3,?4,?5)").bind(&[js_str(new_id()), js_str(class_student_id), js_str(class_subject_id), js_str(semester_id), match score_val { Some(v)=>js_num(v), None=>js_null() }])?).await?;
    }
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn list_notes(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let semester_id = query_param(&req, "semesterId").unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Not found", 404); }
    let d1 = db::db(&ctx.env)?;
    let studs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, cs.absent_s, cs.absent_i, cs.absent_a, s.name FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.class_id=?1 AND cs.status='aktif'").bind(&[js_str(class_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let grades_rows: Vec<serde_json::Value> = if !semester_id.is_empty() { let d1=db::db(&ctx.env)?; db::all(d1.prepare("SELECT class_student_id,class_subject_id,score FROM grades WHERE semester_id=?1").bind(&[js_str(semester_id.clone())])?).await? } else { vec![] };
    let mut grade_map: std::collections::HashMap<String, Option<i64>> = std::collections::HashMap::new();
    for g in &grades_rows { let csid=g.get("class_student_id").and_then(|v|v.as_str()).unwrap_or(""); let subid=g.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or(""); grade_map.insert(format!("{}:{}",csid,subid), g.get("score").and_then(|v|v.as_i64())); }
    let notes_rows: Vec<serde_json::Value> = if !semester_id.is_empty() { let d1=db::db(&ctx.env)?; db::all(d1.prepare("SELECT class_student_id,teacher_note,promotion_status FROM report_notes WHERE semester_id=?1").bind(&[js_str(semester_id.clone())])?).await? } else { vec![] };
    let mut note_map: std::collections::HashMap<String, serde_json::Value> = std::collections::HashMap::new();
    for n in notes_rows { let k = n.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("").to_string(); note_map.insert(k, n); }
    let mut rank_rows: Vec<(String, Vec<Option<i64>>)> = vec![];
    let mut rows_out: Vec<serde_json::Value> = vec![];
    for st in &studs {
        let csid = st.get("class_student_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut scores: Vec<serde_json::Value> = vec![];
        let mut score_vals: Vec<Option<i64>> = vec![];
        for sub in &subs {
            let subid = sub.get("class_subject_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let score = grade_map.get(&format!("{}:{}", csid, subid)).cloned().unwrap_or(None);
            score_vals.push(score);
            scores.push(serde_json::json!({"name": sub.get("name").and_then(|v|v.as_str()).unwrap_or(""), "score": score, "kkm": sub.get("kkm").and_then(|v|v.as_i64()).unwrap_or(60)}));
        }
        let total: i64 = score_vals.iter().map(|s| s.unwrap_or(0)).sum();
        rank_rows.push((csid.clone(), score_vals));
        let note = note_map.get(&csid);
        rows_out.push(serde_json::json!({
            "classStudentId": csid,
            "name": st.get("name").and_then(|v|v.as_str()).unwrap_or(""),
            "total": total,
            "scores": scores,
            "absentS": st.get("absent_s").and_then(|v|v.as_i64()).unwrap_or(0),
            "absentI": st.get("absent_i").and_then(|v|v.as_i64()).unwrap_or(0),
            "absentA": st.get("absent_a").and_then(|v|v.as_i64()).unwrap_or(0),
            "note": note.and_then(|n| n.get("teacher_note")).and_then(|v| v.as_str()).unwrap_or(""),
            "promotionStatus": note.and_then(|n| n.get("promotion_status")).and_then(|v| v.as_str()).unwrap_or("")
        }));
    }
    let ranks = crate::grades::calc_total_rank(&rank_rows);
    for row in rows_out.iter_mut() { if let Some(obj)=row.as_object_mut(){ let id=obj.get("classStudentId").and_then(|v|v.as_str()).unwrap_or("").to_string(); let rank=ranks.get(&id).map(|r|r.rank); obj.insert("rank".into(), match rank { Some(r)=>serde_json::json!(r), None=>serde_json::Value::Null }); } }
    json_response(&serde_json::json!({"students": rows_out}), 200)
}

pub async fn upsert_note(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let body = read_json(&mut req).await?;
    let class_student_id = body_val(&body, "classStudentId");
    let semester_id = body_val(&body, "semesterId");
    let d1 = db::db(&ctx.env)?;
    let cs: Option<serde_json::Value> = db::first(d1.prepare("SELECT id,class_id FROM class_students WHERE id=?1").bind(&[js_str(class_student_id.clone())])?).await?;
    let Some(cs) = cs else { return json_error("Not found", 404); };
    let class_id = cs.get("class_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Forbidden", 403); }
    let existing: Option<serde_json::Value> = { let d1=db::db(&ctx.env)?; db::first(d1.prepare("SELECT id,teacher_note,promotion_status FROM report_notes WHERE class_student_id=?1 AND semester_id=?2").bind(&[js_str(class_student_id.clone()), js_str(semester_id.clone())])?).await? };
    let teacher_note = body_val_opt(&body, "teacherNote");
    let promotion_status = body_val_opt(&body, "promotionStatus");
    if let Some(ex) = existing {
        let id = ex.get("id").and_then(|v|v.as_str()).unwrap_or("").to_string();
        let tn = teacher_note.or_else(|| ex.get("teacher_note").and_then(|v|v.as_str()).map(|s|s.to_string())).unwrap_or_default();
        let ps = promotion_status.or_else(|| ex.get("promotion_status").and_then(|v|v.as_str()).map(|s|s.to_string()));
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("UPDATE report_notes SET teacher_note=?1, promotion_status=?2 WHERE id=?3").bind(&[js_str(tn), js_opt(ps), js_str(id)])?).await?;
    } else {
        let d1 = db::db(&ctx.env)?;
        db::run(d1.prepare("INSERT INTO report_notes (id,class_student_id,semester_id,teacher_note,promotion_status) VALUES (?1,?2,?3,?4,?5)").bind(&[js_str(new_id()), js_str(class_student_id), js_str(semester_id), js_str(teacher_note.unwrap_or_default()), js_opt(promotion_status)])?).await?;
    }
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn generate_notes(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let body = read_json(&mut req).await?;
    let semester_id = body_val(&body, "semesterId");
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Not found", 404); }
    let d1 = db::db(&ctx.env)?;
    let sem: Option<serde_json::Value> = db::first(d1.prepare("SELECT id,name FROM semesters WHERE id=?1").bind(&[js_str(semester_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let studs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, cs.absent_s, cs.absent_i, cs.absent_a, s.name FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.class_id=?1 AND cs.status='aktif'").bind(&[js_str(class_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let grades_rows: Vec<serde_json::Value> = db::all(d1.prepare("SELECT class_student_id,class_subject_id,score FROM grades WHERE semester_id=?1").bind(&[js_str(semester_id.clone())])?).await?;
    let mut grade_map: std::collections::HashMap<String, Option<i64>> = std::collections::HashMap::new();
    for g in &grades_rows { let csid=g.get("class_student_id").and_then(|v|v.as_str()).unwrap_or(""); let subid=g.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or(""); grade_map.insert(format!("{}:{}",csid,subid), g.get("score").and_then(|v|v.as_i64())); }
    let mut rank_rows: Vec<(String, Vec<Option<i64>>)> = vec![];
    struct Row { csid:String, name:String, total:i64, strong:Option<String>, weak:Option<String>, absent_s:i64, absent_i:i64, absent_a:i64 }
    let mut rows: Vec<Row> = vec![];
    for st in &studs {
        let csid = st.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
        let mut scores: Vec<(String, Option<i64>)> = vec![];
        let mut score_vals: Vec<Option<i64>> = vec![];
        for sub in &subs {
            let subid = sub.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
            let name = sub.get("name").and_then(|v|v.as_str()).unwrap_or("").to_string();
            let score = grade_map.get(&format!("{}:{}", csid, subid)).cloned().unwrap_or(None);
            score_vals.push(score);
            scores.push((name, score));
        }
        let total: i64 = score_vals.iter().map(|s| s.unwrap_or(0)).sum();
        rank_rows.push((csid.clone(), score_vals));
        let mut valid: Vec<(String,i64)> = scores.iter().filter_map(|(n,s)| s.map(|v| (n.clone(), v))).collect();
        valid.sort_by(|a,b| b.1.cmp(&a.1));
        let strong = valid.first().map(|x| x.0.clone());
        valid.sort_by(|a,b| a.1.cmp(&b.1));
        let weak = valid.first().map(|x| x.0.clone());
        rows.push(Row { csid, name: st.get("name").and_then(|v|v.as_str()).unwrap_or("").to_string(), total, strong, weak, absent_s: st.get("absent_s").and_then(|v|v.as_i64()).unwrap_or(0), absent_i: st.get("absent_i").and_then(|v|v.as_i64()).unwrap_or(0), absent_a: st.get("absent_a").and_then(|v|v.as_i64()).unwrap_or(0) });
    }
    let ranks = crate::grades::calc_total_rank(&rank_rows);
    let mut count = 0i64;
    for r in rows {
        let rank = ranks.get(&r.csid).map(|x| x.rank);
        let mut parts: Vec<String> = vec![];
        if let Some(strong) = &r.strong { parts.push(format!("memiliki pemahaman yang baik dalam {}", strong)); }
        if let Some(weak) = &r.weak { if Some(weak.clone()) != r.strong { parts.push(format!("perlu bimbingan lebih lanjut dalam {}", weak)); } }
        parts.push(format!("dengan total nilai {}{}", r.total, rank.map(|rk| format!(" (peringkat {})", rk)).unwrap_or_default()));
        let att = if (r.absent_s + r.absent_i + r.absent_a) == 0 { "kehadiran sangat baik".to_string() } else { format!("kehadiran perlu diperhatikan (S:{}, I:{}, A:{})", r.absent_s, r.absent_i, r.absent_a) };
        parts.push(att);
        let first = r.name.split_whitespace().next().unwrap_or(&r.name);
        let note = format!("Ananda {} {}.", first, parts.join(", "));
        let d1 = db::db(&ctx.env)?;
        let existing: Option<serde_json::Value> = db::first(d1.prepare("SELECT id,promotion_status FROM report_notes WHERE class_student_id=?1 AND semester_id=?2").bind(&[js_str(r.csid.clone()), js_str(semester_id.clone())])?).await?;
        let is_genap = sem.as_ref().and_then(|s| s.get("name")).and_then(|v| v.as_str()) == Some("Genap");
        if let Some(ex) = existing {
            let id = ex.get("id").and_then(|v|v.as_str()).unwrap_or("").to_string();
            let promotion = if is_genap { ex.get("promotion_status").and_then(|v|v.as_str()).map(|s|s.to_string()) } else { None };
            let d1 = db::db(&ctx.env)?;
            db::run(d1.prepare("UPDATE report_notes SET teacher_note=?1, promotion_status=?2 WHERE id=?3").bind(&[js_str(note), js_opt(promotion), js_str(id)])?).await?;
        } else {
            let promotion = if is_genap { Some(String::new()) } else { None };
            let d1 = db::db(&ctx.env)?;
            db::run(d1.prepare("INSERT INTO report_notes (id,class_student_id,semester_id,teacher_note,promotion_status) VALUES (?1,?2,?3,?4,?5)").bind(&[js_str(new_id()), js_str(r.csid), js_str(semester_id.clone()), js_str(note), js_opt(promotion)])?).await?;
        }
        count += 1;
    }
    json_response(&serde_json::json!({"ok": true, "generated": count}), 200)
}

pub async fn list_tps(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let d1 = db::db(&ctx.env)?;
    let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, s.id as subject_id, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let d1 = db::db(&ctx.env)?;
    let ctps: Vec<serde_json::Value> = db::all(d1.prepare("SELECT * FROM class_tps WHERE class_id=?1 ORDER BY sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let tp_ids: Vec<String> = ctps.iter().filter_map(|r| r.get("tp_id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
    let mut tp_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if !tp_ids.is_empty() {
        let placeholders: Vec<String> = (1..=tp_ids.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!("SELECT id,text FROM tps WHERE id IN ({})", placeholders.join(","));
        let binds: Vec<wasm_bindgen::JsValue> = tp_ids.iter().cloned().map(js_str).collect();
        let d1 = db::db(&ctx.env)?;
        let rows: Vec<serde_json::Value> = db::all(d1.prepare(&sql).bind(&binds)?).await?;
        for r in rows { if let (Some(id), Some(text)) = (r.get("id").and_then(|v|v.as_str()), r.get("text").and_then(|v|v.as_str())) { tp_map.insert(id.to_string(), text.to_string()); } }
    }
    let class_tps: Vec<serde_json::Value> = ctps.into_iter().map(|mut r| {
        let custom = r.get("custom_text").and_then(|v|v.as_str()).unwrap_or("").to_string();
        let tp_id = r.get("tp_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
        let text = if !custom.is_empty() { custom } else { tp_map.get(&tp_id).cloned().unwrap_or_default() };
        if let Some(obj)=r.as_object_mut(){ obj.insert("text".into(), serde_json::Value::String(text)); }
        r
    }).collect();
    let subjects_out: Vec<serde_json::Value> = subs.iter().map(|s| serde_json::json!({"classSubjectId": s.get("class_subject_id"), "subjectId": s.get("subject_id"), "name": s.get("name"), "kkm": s.get("kkm")})).collect();
    json_response(&serde_json::json!({"class": cls, "subjects": subjects_out, "classTps": class_tps}), 200)
}

pub async fn seed_tps(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let d1 = db::db(&ctx.env)?;
    let cls: Option<ClassRow> = db::first(d1.prepare("SELECT id,school_id,school_year_id,rombel,grade_level,phase,token FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let d1 = db::db(&ctx.env)?;
    let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, s.id as subject_id, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1").bind(&[js_str(class_id.clone())])?).await?;
    let mut created = 0i64;
    let seeds = crate::grades::default_tp_seed();
    for sub in subs {
        let subject_id = sub.get("subject_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
        let sub_name = sub.get("name").and_then(|v|v.as_str()).unwrap_or("").to_lowercase();
        for seed in seeds.iter().filter(|s| s.subject_name.to_lowercase()==sub_name && s.phase==cls.phase) {
            let d1 = db::db(&ctx.env)?;
            let existing: Vec<serde_json::Value> = db::all(d1.prepare("SELECT id, custom_text FROM class_tps WHERE class_id=?1 AND subject_id=?2").bind(&[js_str(class_id.clone()), js_str(subject_id.clone())])?).await?;
            if existing.iter().any(|r| r.get("custom_text").and_then(|v|v.as_str()) == Some(&seed.text)) { continue; }
            let d1 = db::db(&ctx.env)?;
            db::run(d1.prepare("INSERT INTO class_tps (id,class_id,tp_id,subject_id,active,custom_text,sort_order) VALUES (?1,?2,NULL,?3,1,?4,?5)").bind(&[js_str(new_id()), js_str(class_id.clone()), js_str(subject_id.clone()), js_str(seed.text.clone()), js_num(seed.sort_order)])?).await?;
            created += 1;
        }
    }
    json_response(&serde_json::json!({"ok": true, "created": created}), 200)
}

pub async fn create_tp(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Not found", 404); }
    let subject_id = body_val(&body, "subjectId");
    let text = body_val(&body, "text");
    let sort_order = body_num(&body, "sortOrder", 0);
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("INSERT INTO class_tps (id,class_id,tp_id,subject_id,active,custom_text,sort_order) VALUES (?1,?2,NULL,?3,1,?4,?5)").bind(&[js_str(new_id()), js_str(class_id), js_str(subject_id), js_str(text), js_num(sort_order)])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}

pub async fn update_tp(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let id = ctx.param("id").map(|s| s.to_string()).unwrap_or_default();
    let body = read_json(&mut req).await?;
    let d1 = db::db(&ctx.env)?;
    let row: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM class_tps WHERE id=?1").bind(&[js_str(id.clone())])?).await?;
    let Some(row) = row else { return json_error("Not found", 404); };
    let class_id = row.get("class_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM classes WHERE id=?1 AND school_id=?2").bind(&[js_str(class_id), js_str(user.school_id.clone())])?).await?;
    if cls.is_none() { return json_error("Forbidden", 403); }
    let text = body_val_opt(&body, "text").or_else(|| row.get("custom_text").and_then(|v|v.as_str()).map(|s|s.to_string()));
    let active = match body.get("active") { Some(serde_json::Value::Bool(b)) => *b, _ => row.get("active").and_then(|v|v.as_i64()).unwrap_or(1)==1 };
    let d1 = db::db(&ctx.env)?;
    db::run(d1.prepare("UPDATE class_tps SET custom_text=?1, active=?2 WHERE id=?3").bind(&[js_opt(text), js_bool(active), js_str(id)])?).await?;
    json_response(&serde_json::json!({"ok": true}), 200)
}

fn extract_multipart_file(bytes: &[u8], field: &str) -> Option<Vec<u8>> {
    // find boundary from first line
    let mut line_end = 0usize;
    while line_end < bytes.len() && bytes[line_end] != b'\n' { line_end += 1; }
    if line_end == 0 { return None; }
    let mut bend = line_end;
    if bend > 0 && bytes[bend - 1] == b'\r' { bend -= 1; }
    let boundary: &[u8] = &bytes[0..bend];
    if boundary.is_empty() { return None; }
    let needle = format!("name=\"{}\"", field).into_bytes();
    let mut i = 0usize;
    while i + needle.len() < bytes.len() {
        if bytes[i..].starts_with(&needle) {
            // find header/body separator
            let mut j = i;
            while j + 3 < bytes.len() {
                if &bytes[j..j + 4] == b"\r\n\r\n" { j += 4; break; }
                j += 1;
            }
            if j + 3 >= bytes.len() { return None; }
            // find next boundary
            let mut k = j;
            while k + boundary.len() <= bytes.len() {
                if bytes[k..].starts_with(boundary) {
                    let mut end = k;
                    if end >= 2 && bytes[end - 2] == b'\r' && bytes[end - 1] == b'\n' { end -= 2; }
                    return Some(bytes[j..end].to_vec());
                }
                k += 1;
            }
            return Some(bytes[j..].to_vec());
        }
        i += 1;
    }
    None
}

fn to_roman_grade(g: &str) -> String {
    match g.trim().to_uppercase().as_str() {
        "1" => "I".into(), "2" => "II".into(), "3" => "III".into(), "4" => "IV".into(), "5" => "V".into(), "6" => "VI".into(),
        other => other.to_uppercase(),
    }
}
fn grade_number(roman: &str) -> i64 {
    match roman.to_uppercase().as_str() { "I"=>1,"II"=>2,"III"=>3,"IV"=>4,"V"=>5,"VI"=>6, _=>0 }
}

pub async fn import_students(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_admin(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let bytes = req.bytes().await?;
    let file_bytes = extract_multipart_file(&bytes, "file").unwrap_or(bytes.clone());
    let parsed = match crate::dapodik::parse_dapodik_xlsx(&file_bytes) {
        Ok(p) => p,
        Err(e) => return json_error(&e, 400),
    };
    if parsed.students.is_empty() { return json_error("Tidak ada data siswa terbaca dari file", 400); }

    let d1 = db::db(&ctx.env)?;
    let mut school_year: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM school_years WHERE school_id=?1 ORDER BY label DESC LIMIT 1").bind(&[js_str(user.school_id.clone())])?).await?;
    if school_year.is_none() {
        let label = parsed.school_year_label.clone().unwrap_or_else(|| "2026/2027".to_string());
        let yid = new_id();
        let d1 = db::db(&ctx.env)?; db::run(d1.prepare("INSERT INTO school_years (id,school_id,label,active) VALUES (?1,?2,?3,1)").bind(&[js_str(yid.clone()), js_str(user.school_id.clone()), js_str(label.clone())])?).await?;
        for name in ["Ganjil","Genap"] { let sid=new_id(); let d1=db::db(&ctx.env)?; db::run(d1.prepare("INSERT INTO semesters (id,school_year_id,name,report_date) VALUES (?1,?2,?3,NULL)").bind(&[js_str(sid), js_str(yid.clone()), js_str(name.to_string())])?).await?; }
        let d1 = db::db(&ctx.env)?; school_year = db::first(d1.prepare("SELECT * FROM school_years WHERE id=?1").bind(&[js_str(yid)])?).await?;
    }
    let sy = school_year.unwrap();
    let school_year_id = sy.get("id").and_then(|v|v.as_str()).unwrap_or("").to_string();
    let semester_name = query_param(&req, "semester").unwrap_or_else(|| "Ganjil".to_string());
    let d1 = db::db(&ctx.env)?; let sem: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM semesters WHERE school_year_id=?1 AND name=?2 LIMIT 1").bind(&[js_str(school_year_id.clone()), js_str(semester_name.clone())])?).await?;
    let semester_id = sem.and_then(|s| s.get("id").and_then(|v|v.as_str()).map(|x|x.to_string())).unwrap_or_default();

    // group by rombel+grade
    let mut groups: std::collections::BTreeMap<String, (String,String,Vec<crate::dapodik::DapodikStudent>)> = std::collections::BTreeMap::new();
    for st in &parsed.students {
        let grade = to_roman_grade(st.grade_level.clone().unwrap_or_else(|| "V".to_string()).as_str());
        let rombel = st.rombel.clone().unwrap_or_else(|| "Kelas Tanpa Rombel".to_string());
        let key = format!("{}__{}", grade, rombel);
        let e = groups.entry(key).or_insert((grade.clone(), rombel.clone(), vec![]));
        e.2.push(st.clone());
    }

    let mut class_ids: Vec<String> = vec![];
    let mut total = 0i64;
    let mut updated = 0i64;
    let mut moved = 0i64;
    let mut marked_mutasi = 0i64;

    for (_k, (grade_level, rombel, students)) in groups {
        let d1 = db::db(&ctx.env)?; let mut cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM classes WHERE school_id=?1 AND school_year_id=?2 AND rombel=?3").bind(&[js_str(user.school_id.clone()), js_str(school_year_id.clone()), js_str(rombel.clone())])?).await?;
        let class_id = if let Some(c) = &cls { c.get("id").and_then(|v|v.as_str()).unwrap_or("").to_string() } else {
            let id = new_id(); let phase = phase_of(&grade_level).to_string(); let token = rand_token();
            let d1 = db::db(&ctx.env)?; db::run(d1.prepare("INSERT INTO classes (id,school_id,school_year_id,rombel,grade_level,phase,homeroom_user_id,token) VALUES (?1,?2,?3,?4,?5,?6,NULL,?7)").bind(&[js_str(id.clone()), js_str(user.school_id.clone()), js_str(school_year_id.clone()), js_str(rombel.clone()), js_str(grade_level.clone()), js_str(phase), js_str(token)])?).await?;
            let d1 = db::db(&ctx.env)?; cls = db::first(d1.prepare("SELECT * FROM classes WHERE id=?1").bind(&[js_str(id.clone())])?).await?;
            id
        };
        class_ids.push(class_id.clone());

        let d1 = db::db(&ctx.env)?; let existing: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, cs.student_id, s.nisn, s.nis FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.class_id=?1").bind(&[js_str(class_id.clone())])?).await?;
        let mut by_student_id: std::collections::HashMap<String, serde_json::Value> = std::collections::HashMap::new();
        let mut by_nisn: std::collections::HashMap<String, serde_json::Value> = std::collections::HashMap::new();
        let mut by_nis: std::collections::HashMap<String, serde_json::Value> = std::collections::HashMap::new();
        for r in &existing {
            if let Some(id)=r.get("student_id").and_then(|v|v.as_str()) { by_student_id.insert(id.to_string(), r.clone()); }
            if let Some(n)=r.get("nisn").and_then(|v|v.as_str()) { let k=n.trim().to_lowercase(); if !k.is_empty(){ by_nisn.insert(k, r.clone()); } }
            if let Some(n)=r.get("nis").and_then(|v|v.as_str()) { let k=n.trim().to_lowercase(); if !k.is_empty(){ by_nis.insert(k, r.clone()); } }
        }
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for st in students {
            let st_nisn = st.nisn.clone().unwrap_or_default().trim().to_string();
            let st_nis = st.nis.clone().unwrap_or_else(|| st.nipd.clone().unwrap_or_default()).trim().to_string();
            let mut existing_student: Option<serde_json::Value> = None;
            if !st_nisn.is_empty() {
                let d1=db::db(&ctx.env)?; existing_student = db::first(d1.prepare("SELECT * FROM students WHERE school_id=?1 AND school_year_id=?2 AND nisn=?3 LIMIT 1").bind(&[js_str(user.school_id.clone()), js_str(school_year_id.clone()), js_str(st_nisn.clone())])?).await?;
            }
            if existing_student.is_none() && !st_nis.is_empty() {
                let d1=db::db(&ctx.env)?; existing_student = db::first(d1.prepare("SELECT * FROM students WHERE school_id=?1 AND school_year_id=?2 AND nis=?3 LIMIT 1").bind(&[js_str(user.school_id.clone()), js_str(school_year_id.clone()), js_str(st_nis.clone())])?).await?;
            }
            let student_id = if let Some(es) = &existing_student {
                let sid = es.get("id").and_then(|v|v.as_str()).unwrap_or("").to_string();
                let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE students SET nisn=?1, nis=?2, name=?3, gender=?4, birth_place=?5, birth_date=?6, religion=?7, grade_level=?8, rombel=?9, parent_name=?10, father_name=?11, mother_name=?12, address=?13, status_in_dapodik=?14 WHERE id=?15").bind(&[
                    js_opt(st.nisn.clone()), js_opt(if st_nis.is_empty(){None}else{Some(st_nis.clone())}), js_str(st.name.clone()), js_opt(st.gender.clone()), js_opt(st.birth_place.clone()), js_opt(st.birth_date.clone()), js_opt(st.religion.clone()), js_str(grade_level.clone()), js_str(rombel.clone()), js_opt(st.parent_name.clone()), js_opt(st.father_name.clone()), js_opt(st.mother_name.clone()), js_opt(st.address.clone()), js_opt(st.status_raw.clone()), js_str(sid.clone())
                ])?).await?;
                updated += 1; sid
            } else {
                let sid = new_id();
                let d1=db::db(&ctx.env)?; db::run(d1.prepare("INSERT INTO students (id,school_id,school_year_id,nisn,nis,name,gender,birth_place,birth_date,religion,grade_level,rombel,parent_name,father_name,mother_name,address,status_in_dapodik) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)").bind(&[
                    js_str(sid.clone()), js_str(user.school_id.clone()), js_str(school_year_id.clone()), js_opt(st.nisn.clone()), js_opt(if st_nis.is_empty(){None}else{Some(st_nis.clone())}), js_str(st.name.clone()), js_opt(st.gender.clone()), js_opt(st.birth_place.clone()), js_opt(st.birth_date.clone()), js_opt(st.religion.clone()), js_str(grade_level.clone()), js_str(rombel.clone()), js_opt(st.parent_name.clone()), js_opt(st.father_name.clone()), js_opt(st.mother_name.clone()), js_opt(st.address.clone()), js_opt(st.status_raw.clone())
                ])?).await?;
                total += 1; sid
            };
            seen.insert(student_id.clone());

            let membership = by_student_id.get(&student_id).cloned()
                .or_else(|| { let k=st_nisn.trim().to_lowercase(); if k.is_empty(){None}else{ by_nisn.get(&k).cloned() } })
                .or_else(|| { let k=st_nis.trim().to_lowercase(); if k.is_empty(){None}else{ by_nis.get(&k).cloned() } });
            if let Some(mem) = membership {
                let csid = mem.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
                let mem_student_id = mem.get("student_id").and_then(|v|v.as_str()).unwrap_or("").to_string();
                if mem_student_id != student_id {
                    let d1=db::db(&ctx.env)?; let conflict: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM class_students WHERE class_id=?1 AND student_id=?2 LIMIT 1").bind(&[js_str(class_id.clone()), js_str(student_id.clone())])?).await?;
                    if conflict.is_none() {
                        let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE class_students SET student_id=?1, status='aktif', left_at=NULL WHERE id=?2").bind(&[js_str(student_id.clone()), js_str(csid.clone())])?).await?;
                        moved += 1;
                    } else {
                        let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE class_students SET status='mutasi', left_at=?1 WHERE id=?2").bind(&[js_str(now_iso()), js_str(csid.clone())])?).await?;
                    }
                } else {
                    let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE class_students SET status='aktif', left_at=NULL WHERE id=?1").bind(&[js_str(csid)])?).await?;
                }
            } else {
                let d1=db::db(&ctx.env)?; let conflict: Option<serde_json::Value> = db::first(d1.prepare("SELECT id FROM class_students WHERE class_id=?1 AND student_id=?2 LIMIT 1").bind(&[js_str(class_id.clone()), js_str(student_id.clone())])?).await?;
                if conflict.is_none() {
                    let d1=db::db(&ctx.env)?; db::run(d1.prepare("INSERT INTO class_students (id,class_id,student_id,absent_s,absent_i,absent_a,status) VALUES (?1,?2,?3,0,0,0,'aktif')").bind(&[js_str(new_id()), js_str(class_id.clone()), js_str(student_id.clone())])?).await?;
                } else {
                    let cid = conflict.unwrap().get("id").and_then(|v|v.as_str()).unwrap_or("").to_string();
                    let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE class_students SET status='aktif', left_at=NULL WHERE id=?1").bind(&[js_str(cid)])?).await?;
                }
            }
        }
        for row in &existing {
            let sid = row.get("student_id").and_then(|v|v.as_str()).unwrap_or("");
            if !seen.contains(sid) {
                let csid = row.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("");
                let d1=db::db(&ctx.env)?; db::run(d1.prepare("UPDATE class_students SET status='mutasi', left_at=?1 WHERE id=?2").bind(&[js_str(now_iso()), js_str(csid.to_string())])?).await?;
                marked_mutasi += 1;
            }
        }
    }

    json_response(&serde_json::json!({
        "ok": true,
        "total": total,
        "updated": updated,
        "moved": moved,
        "markedMutasi": marked_mutasi,
        "classes": class_ids.len(),
        "schoolYear": { "id": school_year_id, "label": sy.get("label").and_then(|v|v.as_str()).unwrap_or("") },
        "semesterId": semester_id
    }), 200)
}

fn esc(s: &str) -> String {
    s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;")
}

pub async fn print_rekap(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("classId").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let semester_id = query_param(&req, "semesterId").unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT c.*, sy.label as school_year_label FROM classes c LEFT JOIN school_years sy ON sy.id=c.school_year_id WHERE c.id=?1 AND c.school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let d1=db::db(&ctx.env)?; let school: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM schools WHERE id=?1").bind(&[js_str(user.school_id.clone())])?).await?;
    let d1=db::db(&ctx.env)?; let sem: Option<serde_json::Value> = if semester_id.is_empty() { None } else { db::first(d1.prepare("SELECT * FROM semesters WHERE id=?1").bind(&[js_str(semester_id.clone())])?).await? };
    let d1=db::db(&ctx.env)?; let studs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_student_id, s.name, s.nisn, s.nis FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.class_id=?1 AND cs.status='aktif' ORDER BY s.name ASC").bind(&[js_str(class_id.clone())])?).await?;
    let d1=db::db(&ctx.env)?; let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, s.name FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let grades_rows: Vec<serde_json::Value> = if !semester_id.is_empty() { let d1=db::db(&ctx.env)?; db::all(d1.prepare("SELECT class_student_id,class_subject_id,score FROM grades WHERE semester_id=?1").bind(&[js_str(semester_id.clone())])?).await? } else { vec![] };
    let mut grade_map: std::collections::HashMap<String, Option<i64>> = std::collections::HashMap::new();
    for g in &grades_rows { let a=g.get("class_student_id").and_then(|v|v.as_str()).unwrap_or(""); let b=g.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or(""); grade_map.insert(format!("{}:{}",a,b), g.get("score").and_then(|v|v.as_i64())); }
    // compute totals/rank
    let mut rank_rows: Vec<(String, Vec<Option<i64>>)> = vec![];
    for st in &studs { let csid=st.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("").to_string(); let mut vals=vec![]; for sub in &subs { let subid=sub.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or(""); vals.push(grade_map.get(&format!("{}:{}",csid,subid)).cloned().unwrap_or(None)); } rank_rows.push((csid, vals)); }
    let ranks = crate::grades::calc_total_rank(&rank_rows);

    let school_name = school.as_ref().and_then(|s| s.get("name")).and_then(|v|v.as_str()).unwrap_or("-");
    let rombel = cls.get("rombel").and_then(|v|v.as_str()).unwrap_or("-");
    let sem_name = sem.as_ref().and_then(|s| s.get("name")).and_then(|v|v.as_str()).unwrap_or("-");
    let year_label = cls.get("school_year_label").and_then(|v|v.as_str()).unwrap_or("");

    let mut head_cols = String::new();
    for sub in &subs { head_cols.push_str(&format!("<th>{}</th>", esc(sub.get("name").and_then(|v|v.as_str()).unwrap_or("")))); }
    let mut body_rows = String::new();
    for (i, st) in studs.iter().enumerate() {
        let csid = st.get("class_student_id").and_then(|v|v.as_str()).unwrap_or("");
        let mut cells = String::new();
        let mut total: i64 = 0;
        for sub in &subs {
            let subid=sub.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or("");
            let sc = grade_map.get(&format!("{}:{}",csid,subid)).cloned().unwrap_or(None);
            if let Some(v)=sc { total += v; cells.push_str(&format!("<td style='text-align:center'>{}</td>", v)); } else { cells.push_str("<td></td>"); }
        }
        let rank = ranks.get(csid).map(|r| r.rank.to_string()).unwrap_or_default();
        body_rows.push_str(&format!("<tr><td style='text-align:center'>{}</td><td>{}</td><td>{}</td>{}<td style='text-align:center'>{}</td><td style='text-align:center'>{}</td></tr>",
            i+1,
            esc(st.get("name").and_then(|v|v.as_str()).unwrap_or("")),
            esc(st.get("nisn").and_then(|v|v.as_str()).or_else(|| st.get("nis").and_then(|v|v.as_str())).unwrap_or("")),
            cells, total, rank));
    }
    let html = format!(r#"<!doctype html><html><head><meta charset="utf-8"/><title>Rekap Nilai</title>
<style>body{{font-family:Tahoma,Arial,sans-serif;font-size:12px;color:#111}} table{{border-collapse:collapse;width:100%}} th,td{{border:1px solid #333;padding:4px}} th{{background:#f2f2f2}} h2,h3,p{{margin:4px 0}} .meta{{margin-bottom:10px}} @media print{{@page{{size:A4 landscape;margin:10mm}}}}</style></head>
<body>
<h2>Rekap Nilai Kelas {rombel}</h2>
<div class="meta"><p>{school} &middot; Tahun Ajaran {year} &middot; Semester {sem}</p></div>
<table><thead><tr><th>No</th><th>Nama</th><th>NISN/NIS</th>{head}<th>Jumlah</th><th>Rank</th></tr></thead><tbody>{body}</tbody></table>
<script>window.print()</script>
</body></html>"#,
        rombel=esc(rombel), school=esc(school_name), year=esc(year_label), sem=esc(sem_name), head=head_cols, body=body_rows);
    crate::http::html_response(html, 200)
}

pub async fn print_rapor(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let user = get_user(&req, &ctx.env).await?;
    let user = match need_user(&user) { Ok(u) => u.clone(), Err(r) => return Ok(r) };
    let class_id = ctx.param("classId").map(|s| s.to_string()).unwrap_or_default();
    let csid_param = ctx.param("classStudentId").map(|s| s.to_string()).unwrap_or_default();
    if let Err(r) = assert_class_access(&user, &class_id) { return Ok(r); }
    let semester_id = query_param(&req, "semesterId").unwrap_or_default();
    let d1 = db::db(&ctx.env)?;
    let cls: Option<serde_json::Value> = db::first(d1.prepare("SELECT c.*, sy.label as school_year_label FROM classes c LEFT JOIN school_years sy ON sy.id=c.school_year_id WHERE c.id=?1 AND c.school_id=?2").bind(&[js_str(class_id.clone()), js_str(user.school_id.clone())])?).await?;
    let Some(cls) = cls else { return json_error("Not found", 404); };
    let d1=db::db(&ctx.env)?; let school: Option<serde_json::Value> = db::first(d1.prepare("SELECT * FROM schools WHERE id=?1").bind(&[js_str(user.school_id.clone())])?).await?;
    let d1=db::db(&ctx.env)?; let sem: Option<serde_json::Value> = if semester_id.is_empty() { None } else { db::first(d1.prepare("SELECT * FROM semesters WHERE id=?1").bind(&[js_str(semester_id.clone())])?).await? };
    let d1=db::db(&ctx.env)?; let st: Option<serde_json::Value> = db::first(d1.prepare("SELECT cs.id as class_student_id, cs.absent_s, cs.absent_i, cs.absent_a, s.* FROM class_students cs INNER JOIN students s ON s.id=cs.student_id WHERE cs.id=?1 AND cs.class_id=?2").bind(&[js_str(csid_param.clone()), js_str(class_id.clone())])?).await?;
    let Some(st) = st else { return json_error("Siswa tidak ditemukan", 404); };
    let d1=db::db(&ctx.env)?; let subs: Vec<serde_json::Value> = db::all(d1.prepare("SELECT cs.id as class_subject_id, cs.kkm, s.name, s.id as subject_id FROM class_subjects cs INNER JOIN subjects s ON s.id=cs.subject_id WHERE cs.class_id=?1 ORDER BY cs.sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let grades_rows: Vec<serde_json::Value> = if !semester_id.is_empty() { let d1=db::db(&ctx.env)?; db::all(d1.prepare("SELECT class_subject_id,score FROM grades WHERE semester_id=?1 AND class_student_id=?2").bind(&[js_str(semester_id.clone()), js_str(csid_param.clone())])?).await? } else { vec![] };
    let mut gmap: std::collections::HashMap<String, Option<i64>> = std::collections::HashMap::new();
    for g in &grades_rows { let k=g.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or("").to_string(); gmap.insert(k, g.get("score").and_then(|v|v.as_i64())); }
    // TP map per subject (two TP texts if exist)
    let d1=db::db(&ctx.env)?; let ctps: Vec<serde_json::Value> = db::all(d1.prepare("SELECT subject_id, custom_text, sort_order, tp_id FROM class_tps WHERE class_id=?1 AND active=1 ORDER BY sort_order ASC").bind(&[js_str(class_id.clone())])?).await?;
    let tp_ids: Vec<String> = ctps.iter().filter_map(|r| r.get("tp_id").and_then(|v|v.as_str()).map(|s|s.to_string())).collect();
    let mut tp_text_map: std::collections::HashMap<String,String> = std::collections::HashMap::new();
    if !tp_ids.is_empty() {
        let ph: Vec<String>=(1..=tp_ids.len()).map(|i|format!("?{}",i)).collect();
        let binds: Vec<wasm_bindgen::JsValue>=tp_ids.iter().cloned().map(js_str).collect();
        let d1=db::db(&ctx.env)?; let rows: Vec<serde_json::Value> = db::all(d1.prepare(&format!("SELECT id,text FROM tps WHERE id IN ({})", ph.join(","))).bind(&binds)?).await?;
        for r in rows { if let (Some(id),Some(t))=(r.get("id").and_then(|v|v.as_str()), r.get("text").and_then(|v|v.as_str())) { tp_text_map.insert(id.to_string(), t.to_string()); } }
    }
    // note
    let note: Option<serde_json::Value> = if semester_id.is_empty() { None } else { let d1=db::db(&ctx.env)?; db::first(d1.prepare("SELECT * FROM report_notes WHERE class_student_id=?1 AND semester_id=?2").bind(&[js_str(csid_param.clone()), js_str(semester_id.clone())])?).await? };

    let school_name = school.as_ref().and_then(|s| s.get("name")).and_then(|v|v.as_str()).unwrap_or("-");
    let school_addr = school.as_ref().and_then(|s| s.get("address")).and_then(|v|v.as_str()).unwrap_or("");
    let principal = school.as_ref().and_then(|s| s.get("principal_name")).and_then(|v|v.as_str()).unwrap_or("-");
    let principal_nip = school.as_ref().and_then(|s| s.get("principal_nip")).and_then(|v|v.as_str()).unwrap_or("-");
    let rombel = cls.get("rombel").and_then(|v|v.as_str()).unwrap_or("-");
    let phase = cls.get("phase").and_then(|v|v.as_str()).unwrap_or("-");
    let grade_level = cls.get("grade_level").and_then(|v|v.as_str()).unwrap_or("-");
    let year_label = cls.get("school_year_label").and_then(|v|v.as_str()).unwrap_or("-");
    let sem_name = sem.as_ref().and_then(|s| s.get("name")).and_then(|v|v.as_str()).unwrap_or("-");
    let sem_date = sem.as_ref().and_then(|s| s.get("report_date")).and_then(|v|v.as_str()).unwrap_or("-");
    let student_name = st.get("name").and_then(|v|v.as_str()).unwrap_or("-");
    let nisn = st.get("nisn").and_then(|v|v.as_str()).unwrap_or("-");
    let nis = st.get("nis").and_then(|v|v.as_str()).unwrap_or("-");

    let mut rows_html = String::new();
    for (i, sub) in subs.iter().enumerate() {
        let subid = sub.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or("");
        let subject_id = sub.get("subject_id").and_then(|v|v.as_str()).unwrap_or("");
        let name = sub.get("name").and_then(|v|v.as_str()).unwrap_or("");
        let kkm = sub.get("kkm").and_then(|v|v.as_i64()).unwrap_or(60);
        let score = gmap.get(subid).cloned().unwrap_or(None);
        let mut tps_for: Vec<String> = ctps.iter().filter(|r| r.get("subject_id").and_then(|v|v.as_str())==Some(subject_id)).map(|r| {
            let custom = r.get("custom_text").and_then(|v|v.as_str()).unwrap_or("").to_string();
            if !custom.is_empty() { return custom; }
            let tid = r.get("tp_id").and_then(|v|v.as_str()).unwrap_or("");
            tp_text_map.get(tid).cloned().unwrap_or_default()
        }).filter(|t| !t.is_empty()).collect();
        let high = tps_for.get(0).cloned().unwrap_or_else(|| "materi pembelajaran".to_string());
        let low = tps_for.get(1).cloned().unwrap_or_else(|| high.clone());
        let desc = crate::grades::build_description(score, kkm, &crate::grades::Tps{ high: &high, low: &low });
        let score_txt = score.map(|v| v.to_string()).unwrap_or_default();
        rows_html.push_str(&format!("<tr><td style='text-align:center'>{}</td><td>{}</td><td style='text-align:center'>{}</td><td style='text-align:center'>{}</td><td>{}</td></tr>", i+1, esc(name), score_txt, kkm, esc(&desc)));
    }
    let total: i64 = subs.iter().map(|sub| { let subid=sub.get("class_subject_id").and_then(|v|v.as_str()).unwrap_or(""); gmap.get(subid).cloned().unwrap_or(None).unwrap_or(0) }).sum();
    let note_text = note.as_ref().and_then(|n| n.get("teacher_note")).and_then(|v|v.as_str()).unwrap_or("");
    let s_abs = st.get("absent_s").and_then(|v|v.as_i64()).unwrap_or(0);
    let i_abs = st.get("absent_i").and_then(|v|v.as_i64()).unwrap_or(0);
    let a_abs = st.get("absent_a").and_then(|v|v.as_i64()).unwrap_or(0);

    let html = format!(r#"<!doctype html><html><head><meta charset="utf-8"/><title>Rapor - {name}</title>
<style>body{{font-family:Tahoma,Arial,sans-serif;font-size:12px;color:#111}} table{{border-collapse:collapse;width:100%}} th,td{{border:1px solid #333;padding:4px;vertical-align:top}} th{{background:#f2f2f2}} h2,h3,p{{margin:4px 0}} .grid{{display:grid;grid-template-columns:1fr 1fr;gap:8px;margin:8px 0}} .box{{border:1px solid #999;padding:6px}} @media print{{@page{{size:A4 portrait;margin:12mm}}}}</style></head>
<body>
<h2 style="text-align:center;margin-bottom:2px">LAPORAN HASIL BELAJAR (RAPOR)</h2>
<p style="text-align:center;margin-top:0">{school}</p>
<div class="grid">
  <div class="box"><p><b>Nama</b> : {name}</p><p><b>NISN/NIS</b> : {nisn} / {nis}</p><p><b>Kelas</b> : {grade} ({rombel})</p><p><b>Fase</b> : {phase}</p></div>
  <div class="box"><p><b>Sekolah</b> : {school}</p><p><b>Tahun Ajaran</b> : {year}</p><p><b>Semester</b> : {sem}</p><p><b>Alamat</b> : {addr}</p></div>
</div>
<table><thead><tr><th style="width:28px">No</th><th>Mata Pelajaran</th><th style="width:60px">Nilai</th><th style="width:50px">KKM</th><th>Capaian Kompetensi</th></tr></thead>
<tbody>{rows}<tr><td colspan="2" style="text-align:right"><b>Jumlah</b></td><td style="text-align:center"><b>{total}</b></td><td colspan="2"></td></tr></tbody></table>
<div class="grid" style="margin-top:10px">
  <div class="box"><b>Ketidakhadiran</b><p>Sakit: {s} hari</p><p>Izin: {i} hari</p><p>Alpha: {a} hari</p></div>
  <div class="box"><b>Catatan Wali Kelas</b><p>{note}</p></div>
</div>
<div style="display:flex;justify-content:space-between;margin-top:40px">
  <div style="text-align:center">Orang Tua/Wali<br><br><br>____________________</div>
  <div style="text-align:center">{place_date}<br>Kepala Sekolah<br><br><br><b>{principal}</b><br>NIP. {nip}</div>
</div>
<script>window.print()</script>
</body></html>"#,
        name=esc(student_name), school=esc(school_name), nisn=esc(nisn), nis=esc(nis), grade=esc(grade_level), rombel=esc(rombel), phase=esc(phase), year=esc(year_label), sem=esc(sem_name), addr=esc(school_addr), rows=rows_html, total=total, s=s_abs, i=i_abs, a=a_abs, note=esc(note_text), place_date=esc(sem_date), principal=esc(principal), nip=esc(principal_nip)
    );
    crate::http::html_response(html, 200)
}

