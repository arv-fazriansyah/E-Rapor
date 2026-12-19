use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Predikat {
    Baik,
    Cukup,
    PerluBimbingan,
    Belum,
}

pub fn predicate(score: Option<i64>, kkm: i64) -> Predikat {
    let Some(score) = score else { return Predikat::Belum; };
    let interval = ((100 - kkm) as f64 / 3.0).round() as i64;
    let baik_min = kkm + interval;
    let cukup_min = kkm;
    if score > baik_min { Predikat::Baik }
    else if score > cukup_min { Predikat::Cukup }
    else { Predikat::PerluBimbingan }
}

pub struct Tps<'a> {
    pub high: &'a str,
    pub low: &'a str,
}

pub fn build_description(score: Option<i64>, kkm: i64, tps: &Tps<'_>) -> String {
    match predicate(score, kkm) {
        Predikat::Belum => "Belum input nilai!".to_string(),
        Predikat::Baik => format!("Menunjukkan penguasaan yang baik dalam {}.", tps.high),
        Predikat::Cukup => format!("Menunjukkan penguasaan yang cukup dalam {}, perlu peningkatan dalam {}.", tps.high, tps.low),
        Predikat::PerluBimbingan => format!("Perlu bimbingan dalam {}.", tps.low),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RankResult {
    pub total: i64,
    pub rank: i64,
}

pub fn calc_total_rank(rows: &[(String, Vec<Option<i64>>)]) -> std::collections::HashMap<String, RankResult> {
    let mut totals: Vec<(String, i64)> = rows.iter().map(|(id, scores)| {
        let total = scores.iter().map(|s| s.unwrap_or(0)).sum::<i64>();
        (id.clone(), total)
    }).collect();
    totals.sort_by(|a, b| b.1.cmp(&a.1));
    let mut out = std::collections::HashMap::new();
    let mut prev_total: Option<i64> = None;
    let mut prev_rank: i64 = 0;
    for (idx, (id, total)) in totals.iter().enumerate() {
        let rank = if prev_total == Some(*total) { prev_rank } else { (idx as i64) + 1 };
        prev_total = Some(*total);
        prev_rank = rank;
        out.insert(id.clone(), RankResult { total: *total, rank });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TpSeed {
    pub subject_name: String,
    pub phase: String,
    pub sort_order: i64,
    pub text: String,
}

pub fn default_tp_seed() -> Vec<TpSeed> {
    let rows: Vec<(&str,&str,i64,&str)> = vec![
        ("PAIBP","C",1,"membaca dan memahami ayat Al-Qur'an dan hadis terkait pokok bahasan"),
        ("PAIBP","C",2,"mempraktikkan ibadah dan akhlak terpuji dalam kehidupan sehari-hari"),
        ("PKn","C",1,"memahami nilai-nilai Pancasila dan menerapkannya dalam kehidupan sehari-hari"),
        ("PKn","C",2,"menunjukkan sikap menghargai keberagaman dan aturan di lingkungan sekitar"),
        ("B. IND","C",1,"memahami dan menyajikan informasi dari teks bacaan dengan tepat"),
        ("B. IND","C",2,"menulis dan menyampaikan gagasan secara lisan/tulis dengan bahasa yang santun"),
        ("MTK","C",1,"memahami dan menerapkan konsep bilangan, operasi hitung, dan pecahan"),
        ("MTK","C",2,"menyelesaikan masalah matematika terkait pengukuran, geometri, dan data"),
        ("IPAS","C",1,"memahami konsep IPA/IPS dasar dan keterkaitannya dengan kehidupan"),
        ("IPAS","C",2,"melakukan pengamatan sederhana dan menyajikan hasilnya dengan runtut"),
        ("PJOK","C",1,"mempraktikkan gerak dasar dan aktivitas kebugaran jasmani"),
        ("PJOK","C",2,"menerapkan perilaku hidup sehat dan sportivitas"),
        ("B. ING","C",1,"memahami kosa kata dan ungkapan sederhana dalam bahasa Inggris"),
        ("B. ING","C",2,"merespon dan menyampaikan informasi sederhana secara lisan/tulis"),
        ("SENI RUPA","C",1,"mengenal dan mengeksplorasi unsur seni rupa"),
        ("SENI RUPA","C",2,"membuat karya seni rupa sederhana dan menyajikannya"),
        ("KKA","C",1,"memahami konsep dasar koding dan kecakapan digital"),
        ("KKA","C",2,"menerapkan berpikir komputasional dalam tugas sederhana"),
        ("B. SUN","C",1,"memahami kosa kata dan teks sederhana bahasa Sunda"),
        ("B. SUN","C",2,"menggunakan bahasa Sunda dengan santun dalam komunikasi sehari-hari"),
        ("PLH","C",1,"memahami pentingnya menjaga lingkungan hidup"),
        ("PLH","C",2,"mempraktikkan perilaku peduli lingkungan di sekolah dan rumah"),
    ];
    rows.into_iter().map(|(s,p,o,t)| TpSeed{ subject_name:s.to_string(), phase:p.to_string(), sort_order:o, text:t.to_string() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicate_basic() {
        assert_eq!(predicate(None, 60), Predikat::Belum);
        assert_eq!(predicate(Some(85), 60), Predikat::Baik);
        assert_eq!(predicate(Some(65), 60), Predikat::Cukup);
        assert_eq!(predicate(Some(55), 60), Predikat::PerluBimbingan);
    }

    #[test]
    fn description_basic() {
        assert_eq!(build_description(None, 60, &Tps{high:"TP1", low:"TP2"}), "Belum input nilai!");
        let d = build_description(Some(85), 60, &Tps{high:"membaca", low:"menulis"});
        assert!(d.to_lowercase().contains("baik"));
        assert!(d.contains("membaca"));
    }

    #[test]
    fn rank_competition() {
        let rows = vec![
            ("a".to_string(), vec![Some(80), Some(80)]),
            ("b".to_string(), vec![Some(90), Some(90)]),
            ("c".to_string(), vec![Some(80), Some(80)]),
        ];
        let r = calc_total_rank(&rows);
        assert_eq!(r.get("b"), Some(&RankResult{ total:180, rank:1 }));
        assert_eq!(r.get("a"), Some(&RankResult{ total:160, rank:2 }));
        assert_eq!(r.get("c"), Some(&RankResult{ total:160, rank:2 }));
    }
}
