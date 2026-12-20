use calamine::{Reader, Xlsx, Data};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapodikStudent {
    pub name: String,
    pub nisn: Option<String>,
    pub nis: Option<String>,
    pub nipd: Option<String>,
    pub gender: Option<String>,
    pub birth_place: Option<String>,
    pub birth_date: Option<String>,
    pub religion: Option<String>,
    pub grade_level: Option<String>,
    pub rombel: Option<String>,
    pub parent_name: Option<String>,
    pub father_name: Option<String>,
    pub mother_name: Option<String>,
    pub address: Option<String>,
    pub status_raw: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapodikParseResult {
    pub students: Vec<DapodikStudent>,
    pub school_year_label: Option<String>,
    pub downloaded_at: Option<String>,
    pub school_name: Option<String>,
    pub npsn: Option<String>,
}

fn norm(s: &str) -> String {
    s.to_lowercase().trim().replace([' ', '_', '-', '.', ':', '(', ')', '/'], "")
}

fn pick(row: &std::collections::HashMap<String, String>, keys: &[&str]) -> String {
    let norm_map: std::collections::HashMap<String, String> = row.iter().map(|(k,v)| (norm(k), v.clone())).collect();
    // exact-ish
    for k in keys {
        let nk = norm(k);
        if let Some(v) = norm_map.get(&nk) { if !v.trim().is_empty() { return v.trim().to_string(); } }
    }
    // contains
    for k in keys {
        let nk = norm(k);
        if let Some((_,v)) = norm_map.iter().find(|(hk, v)| hk.contains(&nk) && !v.trim().is_empty()) {
            return v.trim().to_string();
        }
    }
    String::new()
}

fn pick_opt(row: &std::collections::HashMap<String, String>, keys: &[&str]) -> Option<String> {
    let v = pick(row, keys);
    if v.is_empty() { None } else { Some(v) }
}

fn normalize_date(v: &str) -> Option<String> {
    let t = v.trim();
    if t.is_empty() { return None; }
    // find embedded yyyy-mm-dd anywhere (e.g. "Tanggal Unduh: 2023-07-31 10:50:04")
    let bytes = t.as_bytes();
    if bytes.len() >= 10 {
        for i in 0..=bytes.len()-10 {
            let s = &t[i..i+10];
            if s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-'
                && s[0..4].chars().all(|c| c.is_ascii_digit())
                && s[5..7].chars().all(|c| c.is_ascii_digit())
                && s[8..10].chars().all(|c| c.is_ascii_digit()) {
                return Some(s.to_string());
            }
        }
    }
    // dd/mm/yyyy or dd-mm-yyyy
    let parts: Vec<&str> = t.split(['/', '-']).collect();
    if parts.len() == 3 && parts[2].len() == 4 {
        let dd = format!("{:0>2}", parts[0]);
        let mm = format!("{:0>2}", parts[1]);
        let yyyy = parts[2];
        if yyyy.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("{}-{}-{}", yyyy, mm, dd));
        }
    }
    // serial number
    if let Ok(n) = t.parse::<f64>() {
        if n > 20000.0 && n < 60000.0 {
            // Excel serial date (1900 system, with the 1900 leap year bug)
            let days = (n.floor() as i64) - 25569; // days since 1970-01-01
            let ms = days as f64 * 86400000.0;
            let d = js_sys_like_date(ms);
            return d;
        }
    }
    Some(t.to_string())
}

fn js_sys_like_date(ms: f64) -> Option<String> {
    // compute yyyy-mm-dd from epoch ms without js_sys (works in native too)
    let days = (ms / 86400000.0).floor() as i64;
    // civil date from days since 1970-01-01 (algorithm from Howard Hinnant)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe/1460 + doe/36524 - doe/146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365*yoe + yoe/4 - yoe/100);
    let mp = (5*doy + 2)/153;
    let d = doy - (153*mp+2)/5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    Some(format!("{:04}-{:02}-{:02}", year, m, d))
}

fn detect_school_year(downloaded_at: Option<&str>) -> Option<String> {
    let d = downloaded_at?;
    let s = &d[0..10.min(d.len())];
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 { return None; }
    let year: i32 = parts[0].parse().ok()?;
    let month: i32 = parts[1].parse().ok()?;
    if !(1..=12).contains(&month) { return None; }
    let (start, end) = if month >= 7 { (year, year+1) } else { (year-1, year) };
    Some(format!("{}/{}", start, end))
}

fn cell_to_string(d: &Data) -> String {
    match d {
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 { format!("{}", *f as i64) } else { f.to_string() }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => if *b { "TRUE".to_string() } else { "FALSE".to_string() },
        Data::DateTime(dt) => {
            // calamine datetime as excel float
            let v = dt.as_f64();
            if v > 20000.0 && v < 60000.0 {
                if let Some(s) = normalize_date(&v.to_string()) { return s; }
            }
            v.to_string()
        }
        Data::DateTimeIso(s) => s.trim().to_string(),
        Data::DurationIso(s) => s.trim().to_string(),
        _ => String::new(),
    }
}

pub fn parse_dapodik_xlsx(bytes: &[u8]) -> Result<DapodikParseResult, String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut wb: Xlsx<_> = Xlsx::new(cursor).map_err(|e| format!("Gagal membaca XLSX: {}", e))?;
    // pick first sheet, or one containing 'daftar'/'pd'
    let sheet_names = wb.sheet_names().to_vec();
    let mut chosen = sheet_names.first().cloned().unwrap_or_default();
    for n in &sheet_names {
        let l = n.to_lowercase();
        if l.contains("daftar") || l.contains("pd") || l.contains("siswa") { chosen = n.clone(); break; }
    }
    let range = wb.worksheet_range(&chosen).map_err(|e| format!("Sheet tidak bisa dibaca: {}", e))?;
    let rows: Vec<Vec<Data>> = range.rows().map(|r| r.to_vec()).collect();
    if rows.is_empty() { return Err("File kosong".to_string()); }

    let max_scan = rows.len().min(40);
    let mut header_idx: Option<usize> = None;
    let mut best_score: i32 = -1;
    for i in 0..max_scan {
        let texts: Vec<String> = rows[i].iter().map(cell_to_string).filter(|s| !s.is_empty()).collect();
        if texts.len() < 3 { continue; }
        let mut score = 0i32;
        for t in &texts {
            let n = norm(t);
            if n.contains("nama") { score += 3; }
            if n.contains("nisn") { score += 3; }
            if n.contains("nipd") || n == "nis" { score += 2; }
            if n.contains("kelamin") || n.contains("jk") { score += 1; }
            if n.contains("rombel") || n.contains("kelas") { score += 1; }
            if n.contains("tempatlahir") { score += 1; }
            if n.contains("tanggallahir") { score += 1; }
            if n.contains("agama") { score += 1; }
        }
        if score > best_score { best_score = score; header_idx = Some(i); }
    }
    let header_idx = header_idx.filter(|_| best_score >= 5).ok_or_else(|| "Header kolom Dapodik tidak ditemukan".to_string())?;
    let headers: Vec<String> = rows[header_idx].iter().map(cell_to_string).collect();

    let mut out: Vec<DapodikStudent> = vec![];
    for r in rows.iter().skip(header_idx + 1) {
        let mut obj: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let mut has = false;
        for (idx, h) in headers.iter().enumerate() {
            if h.is_empty() { continue; }
            let val = r.get(idx).map(cell_to_string).unwrap_or_default();
            if !val.is_empty() { has = true; }
            obj.insert(h.clone(), val);
        }
        if !has { continue; }
        let name = pick(&obj, &["Nama", "Nama Peserta Didik", "Nama PD"]);
        let nisn = pick_opt(&obj, &["NISN"]);
        let nipd = pick_opt(&obj, &["NIPD"]);
        let nis = pick_opt(&obj, &["NIS"]).or_else(|| nipd.clone());
        let gender = pick_opt(&obj, &["JK", "Jenis Kelamin", "L/P"]);
        let birth_place = pick_opt(&obj, &["Tempat Lahir"]);
        let birth_date = normalize_date(&pick(&obj, &["Tanggal Lahir"]));
        let religion = pick_opt(&obj, &["Agama"]);
        let grade_level = pick_opt(&obj, &["Tingkat Kelas", "Tingkat", "Kelas"]);
        let rombel = pick_opt(&obj, &["Rombel Saat Ini", "Rombel", "Nama Rombel"]);
        let parent_name = pick_opt(&obj, &["Nama Wali", "Nama Ayah", "Nama Ibu", "Nama Orang Tua"]);
        let father_name = pick_opt(&obj, &["Nama Ayah"]);
        let mother_name = pick_opt(&obj, &["Nama Ibu"]);
        let address = pick_opt(&obj, &["Alamat", "Alamat Jalan"]);
        let status_raw = pick_opt(&obj, &["Status", "Status Siswa", "Jenis Keluar"]);
        if name.is_empty() && nisn.is_none() && nipd.is_none() { continue; }
        out.push(DapodikStudent { name, nisn, nis, nipd, gender, birth_place, birth_date, religion, grade_level, rombel, parent_name, father_name, mother_name, address, status_raw });
    }

    // metadata
    let mut downloaded_at: Option<String> = None;
    let mut school_name: Option<String> = None;
    let mut npsn: Option<String> = None;
    let meta_scan = rows.len().min(15);
    for i in 0..meta_scan {
        let texts: Vec<String> = rows[i].iter().map(cell_to_string).filter(|s| !s.is_empty()).collect();
        let joined = texts.join(" ");
        let low = joined.to_lowercase();
        if downloaded_at.is_none() && (low.contains("tanggal unduh") || low.contains("diunduh")) {
            for t in &texts {
                let nd = normalize_date(t);
                if let Some(ndv) = nd { if ndv.len() >= 10 && ndv.chars().nth(4)==Some('-') { downloaded_at = Some(ndv[0..10].to_string()); break; } }
            }
        }
        if school_name.is_none() && (low.contains("sekolah") || low.contains("nama satuan")) {
            for t in &texts { let tl=t.trim(); if !tl.is_empty() && !tl.to_lowercase().contains("sekolah :") && !tl.to_lowercase().contains("nama") && tl.len()>3 { school_name = Some(tl.to_string()); break; } }
        }
        if npsn.is_none() && low.contains("npsn") {
            for t in &texts { let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect(); if digits.len() >= 6 { npsn = Some(digits); break; } }
        }
    }
    let school_year_label = detect_school_year(downloaded_at.as_deref());
    Ok(DapodikParseResult { students: out, school_year_label, downloaded_at, school_name, npsn })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_year_from_date() {
        assert_eq!(detect_school_year(Some("2026-07-10")), Some("2026/2027".to_string()));
        assert_eq!(detect_school_year(Some("2026-01-10")), Some("2025/2026".to_string()));
    }
}
