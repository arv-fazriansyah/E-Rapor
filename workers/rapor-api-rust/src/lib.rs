pub mod http;
pub mod auth;
pub mod grades;

#[cfg(target_arch = "wasm32")]
pub mod db;
#[cfg(target_arch = "wasm32")]
pub mod routes;

#[cfg(target_arch = "wasm32")]
use worker::*;

#[cfg(target_arch = "wasm32")]
#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    console_error_panic_hook::set_once();
    let router = Router::new();
    router
        .get_async("/api/health", routes::api::health)
        .get_async("/api/me", routes::api::me)
        .post_async("/api/auth/register-admin", routes::api::register_admin)
        .post_async("/api/auth/class-login", routes::api::class_login)
        .post_async("/api/auth/login", routes::api::login)
        .post_async("/api/auth/reset-password", routes::api::reset_password)
        .post_async("/api/auth/logout", routes::api::logout)
        .get_async("/api/school-lookup", routes::api::school_lookup)
        .put_async("/api/school", routes::api::update_school)
        .post_async("/api/school-years", routes::api::create_school_year)
        .get_async("/api/school-years", routes::api::list_school_years)
        .delete_async("/api/school-years/:id", routes::api::delete_school_year)
        .get_async("/api/classes", routes::api::list_classes)
        .post_async("/api/classes/:id/claim", routes::api::claim_class)
        .get_async("/api/classes/:id/students", routes::api::list_students)
        .put_async("/api/class-students/:id/status", routes::api::update_student_status)
        .run(req, env)
        .await
        .or_else(|e| {
            let msg = e.to_string();
            if msg.contains("NotFound") || msg.contains("not found") || msg.contains("Route not found") {
                crate::http::json_error("Not found", 404)
            } else {
                crate::http::json_error(&format!("Internal error: {}", msg), 500)
            }
        })
}
