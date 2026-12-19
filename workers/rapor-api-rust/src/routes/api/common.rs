use worker::*;
use serde::{Deserialize, Serialize};
use crate::http::{json_response, json_error, html_response, get_cookie, with_set_cookie, query_param, now_iso, now_ms};
use crate::auth::{hash_password, verify_password, session_cookie, clear_session_cookie, new_id};
use crate::db;

#[derive(Deserialize)]
struct AnyBody(serde_json::Value);
pub(crate) fn body_val(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}
pub(crate) fn body_val_opt(v: &serde_json::Value, key: &str) -> Option<String> {
    let s = body_val(v, key);
    if s.is_empty() { None } else { Some(s) }
}
pub(crate) fn body_num(v: &serde_json::Value, key: &str, def: i64) -> i64 {
    match v.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(def),
        Some(serde_json::Value::String(s)) => s.parse().unwrap_or(def),
        _ => def,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionUser {
    pub(crate) id: String,
    pub(crate) school_id: String,
    pub(crate) role: String,
    pub(crate) name: String,
    pub(crate) email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) class_id: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct SessionRow { pub(crate) id: String, pub(crate) user_id: Option<String>, pub(crate) class_id: Option<String>, pub(crate) expires_at: String }
#[derive(Deserialize)]
pub(crate) struct UserRow { pub(crate) id: String, pub(crate) school_id: String, pub(crate) role: String, pub(crate) name: String, pub(crate) email: String, pub(crate) password_hash: String }
#[derive(Deserialize)]
pub(crate) struct ClassRow { pub(crate) id: String, pub(crate) school_id: String, pub(crate) school_year_id: String, pub(crate) rombel: String, pub(crate) grade_level: String, pub(crate) phase: String, pub(crate) token: String }
#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct SchoolRow { pub(crate) id: String, pub(crate) name: Option<String>, pub(crate) npsn: Option<String>, pub(crate) email: Option<String>, pub(crate) address: Option<String>, pub(crate) village: Option<String>, pub(crate) district: Option<String>, pub(crate) regency: Option<String>, pub(crate) principal_name: Option<String>, pub(crate) principal_nip: Option<String>, pub(crate) license_code: Option<String>, pub(crate) status: String, pub(crate) created_at: String }

fn internal_id(prefix: &str, id: &str) -> String { format!("{}:{}", prefix, id) }

pub(crate) async fn get_user(req: &Request, env: &Env) -> Result<Option<SessionUser>> {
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

pub(crate) fn need_user(u: &Option<SessionUser>) -> std::result::Result<&SessionUser, Response> {
    u.as_ref().ok_or_else(|| json_error("Unauthorized", 401).unwrap())
}
pub(crate) fn need_admin(u: &Option<SessionUser>) -> std::result::Result<&SessionUser, Response> {
    let user = need_user(u)?;
    if user.role != "admin" { return Err(json_error("Forbidden", 403).unwrap()); }
    Ok(user)
}
pub(crate) fn assert_class_access(u: &SessionUser, class_id: &str) -> std::result::Result<(), Response> {
    if let Some(cid) = &u.class_id {
        if cid != class_id { return Err(json_error("Forbidden", 403).unwrap()); }
    }
    Ok(())
}
pub(crate) fn phase_of(grade: &str) -> &'static str {
    match grade.to_uppercase().as_str() {
        "I"|"II"|"1"|"2" => "A",
        "III"|"IV"|"3"|"4" => "B",
        "V"|"VI"|"5"|"6" => "C",
        _ => "C",
    }
}
pub(crate) fn to_roman(g: &str) -> String {
    match g.trim().to_uppercase().as_str() {
        "1" => "I".into(), "2" => "II".into(), "3" => "III".into(), "4" => "IV".into(), "5" => "V".into(), "6" => "VI".into(),
        other => other.to_uppercase(),
    }
}
pub(crate) fn rand_token() -> String {
    let mut b = [0u8; 4];
    getrandom::getrandom(&mut b).ok();
    hex::encode(b)[..6].to_uppercase()
}
pub(crate) fn normalize_license_codes(env: &Env) -> Vec<String> {
    let raw = env.var("LICENSE_CODES").ok().map(|v| v.to_string()).unwrap_or_default();
    let mut codes: Vec<String> = raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if codes.is_empty() { codes.push("RAPOR-DEMO-2026".to_string()); }
    // always accept built-in demo code
    if !codes.iter().any(|c| c == "RAPOR-DEMO-2026") { codes.push("RAPOR-DEMO-2026".to_string()); }
    codes
}
pub(crate) async fn read_json(req: &mut Request) -> Result<serde_json::Value> {
    let text = req.text().await.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!({}));
    Ok(v)
}

pub(crate) fn js_opt(v: Option<String>) -> wasm_bindgen::JsValue {
    match v { Some(s) => wasm_bindgen::JsValue::from_str(&s), None => wasm_bindgen::JsValue::NULL }
}
pub(crate) fn js_str(v: String) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_str(&v) }
pub(crate) fn js_bool(v: bool) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_bool(v) }
pub(crate) fn js_num(v: i64) -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::from_f64(v as f64) }
pub(crate) fn js_null() -> wasm_bindgen::JsValue { wasm_bindgen::JsValue::NULL }

