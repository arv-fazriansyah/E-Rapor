use worker::*;
use crate::db;
use crate::http::{json_response, json_error, now_iso};
use crate::auth::new_id;
use super::common::*;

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
