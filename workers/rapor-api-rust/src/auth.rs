use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

const ITERATIONS: u32 = 100_000;
const KEY_LEN: usize = 32;
const SALT_LEN: usize = 16;

fn to_hex(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    hex::decode(s).ok()
}

fn pbkdf2_hash(password: &str, salt: &[u8]) -> [u8; KEY_LEN] {
    let mut out = [0u8; KEY_LEN];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, ITERATIONS, &mut out);
    out
}

fn random_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    getrandom::getrandom(&mut salt).expect("random salt");
    salt
}

pub fn hash_password(password: &str) -> String {
    let salt = random_salt();
    let hash = pbkdf2_hash(password, &salt);
    format!("pbkdf2:{}:{}", to_hex(&salt), to_hex(&hash))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split(':').collect();
    if parts.len() != 3 || parts[0] != "pbkdf2" {
        return false;
    }
    let Some(salt) = from_hex(parts[1]) else { return false; };
    let Some(expected) = from_hex(parts[2]) else { return false; };
    let actual = pbkdf2_hash(password, &salt);
    actual.as_slice() == expected.as_slice()
}

pub fn session_cookie(id: &str, max_age_sec: i64) -> String {
    format!("sid={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", urlencoding::encode(id), max_age_sec)
}

pub fn clear_session_cookie() -> String {
    "sid=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0".to_string()
}

pub fn read_session_id(cookie_header: Option<&str>) -> Option<String> {
    let header = cookie_header?;
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(v) = trimmed.strip_prefix("sid=") {
            let decoded = urlencoding::decode(v).ok()?.into_owned();
            if !decoded.is_empty() { return Some(decoded); }
        }
    }
    None
}

pub fn new_id() -> String {
    // simple uuid v4 from random bytes
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("random id");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7],b[8],b[9],b[10],b[11],b[12],b[13],b[14],b[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_format_and_verify() {
        let h = hash_password("secret123");
        assert!(h.starts_with("pbkdf2:"));
        let parts: Vec<&str> = h.split(':').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].len(), 32); // 16 bytes hex
        assert_eq!(parts[2].len(), 64); // 32 bytes hex
        assert!(verify_password("secret123", &h));
        assert!(!verify_password("wrong", &h));
    }

    #[test]
    fn verify_rejects_bad_format() {
        assert!(!verify_password("x", "nope"));
        assert!(!verify_password("x", "bcrypt:aa:bb"));
        assert!(!verify_password("x", "pbkdf2:zzzz:bb"));
    }

    #[test]
    fn cookie_round_trip() {
        let c = session_cookie("abc-123", 3600);
        assert!(c.contains("sid=abc-123"));
        assert!(c.contains("HttpOnly"));
        let id = read_session_id(Some(&format!("foo=1; {}", c.split(';').next().unwrap())));
        assert_eq!(id.as_deref(), Some("abc-123"));
    }

    #[test]
    fn read_session_id_missing() {
        assert_eq!(read_session_id(None), None);
        assert_eq!(read_session_id(Some("a=b; c=d")), None);
    }

    #[test]
    fn new_id_is_uuid_like() {
        let id = new_id();
        assert_eq!(id.len(), 36);
        assert_eq!(id.chars().filter(|c| *c == '-').count(), 4);
    }
}
