use worker::*;
use crate::db;
use crate::http::{json_response, json_error, query_param};
use crate::auth::new_id;
use super::common::*;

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
