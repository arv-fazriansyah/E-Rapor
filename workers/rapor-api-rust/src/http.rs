use serde::Serialize;

pub fn json_error_message(msg: &str) -> String {
    serde_json::json!({"error": msg}).to_string()
}

pub fn ok_json() -> String {
    serde_json::json!({"ok": true}).to_string()
}

#[derive(Serialize)]
pub struct OkResponse {
    pub ok: bool,
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use worker::*;

    pub fn json_response<T: serde::Serialize>(value: &T, status: u16) -> Result<Response> {
        let mut resp = Response::from_json(value)?;
        resp = resp.with_status(status);
        resp.headers_mut().set("content-type", "application/json; charset=utf-8")?;
        Ok(resp)
    }

    pub fn json_error(msg: &str, status: u16) -> Result<Response> {
        json_response(&serde_json::json!({"error": msg}), status)
    }

    pub fn html_response(html: String, status: u16) -> Result<Response> {
        let mut resp = Response::from_html(html)?;
        resp = resp.with_status(status);
        resp.headers_mut().set("content-type", "text/html; charset=utf-8")?;
        Ok(resp)
    }

    pub fn get_cookie(req: &Request, name: &str) -> Option<String> {
        let header = req.headers().get("Cookie").ok().flatten()?;
        for part in header.split(';') {
            let trimmed = part.trim();
            if let Some(v) = trimmed.strip_prefix(&format!("{}=", name)) {
                return urlencoding::decode(v).ok().map(|s| s.into_owned());
            }
        }
        None
    }

    pub fn with_set_cookie(mut resp: Response, cookie: &str) -> Result<Response> {
        resp.headers_mut().set("Set-Cookie", cookie)?;
        Ok(resp)
    }

    pub fn query_param(req: &Request, key: &str) -> Option<String> {
        let url = req.url().ok()?;
        for (k, v) in url.query_pairs() {
            if k == key { return Some(v.into_owned()); }
        }
        None
    }

    pub fn now_iso() -> String {
        js_sys::Date::new_0().to_iso_string().into()
    }

    pub fn now_ms() -> f64 {
        js_sys::Date::now()
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_body_shape() {
        let body: serde_json::Value = serde_json::from_str(&ok_json()).unwrap();
        assert_eq!(body["ok"], true);
    }

    #[test]
    fn error_body_shape() {
        let body: serde_json::Value = serde_json::from_str(&json_error_message("boom")).unwrap();
        assert_eq!(body["error"], "boom");
    }
}
