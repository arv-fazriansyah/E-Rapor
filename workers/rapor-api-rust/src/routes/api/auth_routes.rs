use worker::*;
use crate::db;
use crate::http::{json_response, json_error, with_set_cookie, query_param, now_iso, now_ms};
use crate::auth::{hash_password, verify_password, session_cookie, clear_session_cookie, new_id};
use crate::http::get_cookie;
use super::common::*;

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
