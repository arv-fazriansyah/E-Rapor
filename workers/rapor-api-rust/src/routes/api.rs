pub mod common;
pub mod auth_routes;
pub mod school;
pub mod classes;
pub mod assessment;
pub mod import_print;

pub use auth_routes::{health, me, register_admin, class_login, login, reset_password, logout, school_lookup};
pub use school::{update_school, create_school_year, list_school_years, delete_school_year};
pub use classes::{list_classes, claim_class, list_students, update_student_status, list_subjects, setup_subjects};
pub use assessment::{list_grades, upsert_grade, list_notes, upsert_note, generate_notes, list_tps, seed_tps, create_tp, update_tp};
pub use import_print::{import_students, print_rekap, print_rapor};
