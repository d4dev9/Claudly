use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_BODY_BYTES: u64 = 4 * 1024 * 1024;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn parse_date(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

pub fn parse_retry_after_ms(headers: &[(String, String)], now: i64) -> Option<i64> {
    let raw = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
        .map(|(_, v)| v.trim())?;
    if raw.is_empty() {
        return None;
    }
    if let Ok(secs) = raw.parse::<i64>() {
        return Some((secs * 1000).max(1000));
    }
    chrono::DateTime::parse_from_rfc2822(raw)
        .ok()
        .map(|dt| (dt.timestamp_millis() - now).max(1000))
}

pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn is_safe_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.is_empty() || url.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace()) {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.starts_with('.') && !host.contains('@')
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
    pub retry_after_ms: Option<i64>,
}

impl ApiError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        ApiError {
            status,
            message: message.into(),
            retry_after_ms: None,
        }
    }

    pub fn with_retry_after(status: u16, message: impl Into<String>, retry_after_ms: Option<i64>) -> Self {
        ApiError {
            status,
            message: message.into(),
            retry_after_ms,
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApiError {}

pub type Result<T> = std::result::Result<T, ApiError>;

pub struct Response {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

pub trait Http: Send {
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Response>;
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response>;
}

pub struct Ureq(ureq::Agent);

impl Default for Ureq {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .new_agent();
        Ureq(agent)
    }
}

fn read(res: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Response> {
    let mut res = res.map_err(|e| ApiError::new(0, e.to_string()))?;
    let headers = res
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    let status = res.status().as_u16();
    let body = res
        .body_mut()
        .with_config()
        .limit(MAX_BODY_BYTES)
        .read_to_string()
        .map_err(|e| ApiError::new(status, e.to_string()))?;
    Ok(Response { status, body, headers })
}

impl Http for Ureq {
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Response> {
        let mut req = self.0.post(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        read(req.send_json(body))
    }

    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
        let mut req = self.0.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        read(req.call())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_https_urls_strictly() {
        assert!(is_safe_https_url("https://api.anthropic.com/api/oauth/usage"));
        assert!(is_safe_https_url("https://claude.ai/oauth/authorize?code=true"));
        assert!(!is_safe_https_url("http://api.anthropic.com/usage"));
        assert!(!is_safe_https_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_safe_https_url("javascript:alert(1)"));
        assert!(!is_safe_https_url("https://"));
        assert!(!is_safe_https_url("https://user@evil.com/path"));
        assert!(!is_safe_https_url("https://api.anthropic.com/path with space"));
    }

    #[test]
    fn encodes_uri_components_safely() {
        assert_eq!(encode_uri_component("a&b=c+d#e"), "a%26b%3Dc%2Bd%23e");
        assert_eq!(encode_uri_component("user:profile"), "user%3Aprofile");
    }
}
