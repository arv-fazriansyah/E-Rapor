use worker::*;
use std::collections::HashMap;
use crate::db;
use crate::http::{json_response, json_error, query_param, now_iso, html_response};
use crate::auth::new_id;
use crate::grades::calc_total_rank;
use crate::dapodik::parse_dapodik_xlsx;
use super::common::*;

pub(crate) fn extract_multipart_file(bytes: &[u8], field: &str) -> Option<Vec<u8>> {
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

