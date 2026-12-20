use worker::*;
use crate::db;
use crate::http::{json_response, json_error, now_iso};
use crate::auth::new_id;
use super::common::*;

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
    let sems_out: Vec<serde_json::Value> = sems.into_iter().map(|s| serde_json::json!({
        "id": s.get("id").and_then(|v|v.as_str()).unwrap_or(""),
        "schoolYearId": s.get("school_year_id").and_then(|v|v.as_str()).unwrap_or(""),
        "name": s.get("name").and_then(|v|v.as_str()).unwrap_or(""),
        "reportDate": s.get("report_date").and_then(|v|v.as_str())
    })).collect();
    json_response(&serde_json::json!({"years": years, "semesters": sems_out}), 200)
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