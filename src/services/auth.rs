use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;

use crate::infra::config::{Config, Endpoints};
use crate::infra::http::{encode_uri_component, now_ms, parse_date, parse_retry_after_ms, ApiError, Http, Response, Result};
use crate::infra::storage::{read_private_secret, remove_private_secret, write_private_secret};

pub const SCOPE: &str = "org:create_api_key user:profile user:inference";
pub const UA: &str = "claude-cli/2.1.181 (external, cli)";

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "[REDACTED]"))
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub pct: f64,
    pub reset_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scoped {
    pub label: String,
    pub pct: f64,
    pub reset_ms: Option<i64>,
    #[serde(default)]
    pub share: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Product {
    pub label: String,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Limits {
    pub session: Window,
    pub week: Window,
    pub scoped: Vec<Scoped>,
    #[serde(default)]
    pub by_product: Vec<Product>,
    #[serde(default)]
    pub weekly_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub email: Option<String>,
    pub name: Option<String>,
    pub plan: Option<String>,
}

struct Pending {
    verifier: String,
    state: String,
}

pub fn default_data_dir() -> PathBuf {
    Config::path()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub struct Auth {
    http: Box<dyn Http>,
    endpoints: Endpoints,
    token_path: PathBuf,
    tokens: Option<Tokens>,
    pending: Option<Pending>,
    profile: Option<Profile>,
    unreadable: bool,
    rate_limit: Vec<(String, String)>,
}

fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn random_b64() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("system randomness");
    b64url(&buf)
}

fn limits(j: &Value) -> Limits {
    let empty = || Window { pct: 0.0, reset_ms: None };
    let week = j.get("seven_day").and_then(window);
    let weekly_only = j.get("five_hour").is_none_or(Value::is_null) && week.is_some();
    Limits {
        session: if weekly_only {
            week.clone()
        } else {
            j.get("five_hour").and_then(window)
        }
        .unwrap_or_else(empty),
        week: week.unwrap_or_else(empty),
        scoped: scoped_weeks(j),
        by_product: by_product(j),
        weekly_only,
    }
}

fn window(o: &Value) -> Option<Window> {
    let pct = o.get("utilization")?.as_f64()?;
    let reset_ms = o
        .get("resets_at")
        .and_then(Value::as_str)
        .and_then(parse_date)
        .map(|t| t - now_ms());
    Some(Window { pct, reset_ms })
}

fn scoped_weeks(j: &Value) -> Vec<Scoped> {
    let share = |i: usize| {
        j.get("weekly_scoped_shares")?
            .as_array()?
            .iter()
            .find(|s| s.get("limit_index").and_then(Value::as_u64) == Some(i as u64))?
            .get("allowance_percent_of_weekly")?
            .as_f64()
    };
    let mut out: Vec<Scoped> = j
        .get("limits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, l)| l.get("kind").and_then(Value::as_str) == Some("weekly_scoped"))
        .filter_map(|(i, l)| {
            let pct = l.get("percent")?.as_f64()?;
            let label = l
                .pointer("/scope/model/display_name")?
                .as_str()
                .filter(|s| !s.is_empty())?;
            let reset_ms = l
                .get("resets_at")
                .and_then(Value::as_str)
                .and_then(parse_date)
                .map(|t| t - now_ms());
            Some(Scoped { label: label.into(), pct, reset_ms, share: share(i) })
        })
        .collect();
    if out.is_empty() {
        for (key, label) in [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")] {
            if let Some(w) = j.get(key).and_then(window) {
                out.push(Scoped { label: label.into(), pct: w.pct, reset_ms: w.reset_ms, share: None });
            }
        }
    }
    out
}

fn by_product(j: &Value) -> Vec<Product> {
    let mut out: Vec<Product> = j
        .pointer("/seven_day_breakdown/rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let label = r.get("display_name")?.as_str().filter(|s| !s.is_empty())?;
            Some(Product { label: label.into(), pct: r.get("percent")?.as_f64()? })
        })
        .collect();
    let has_cowork = out.iter().any(|p| p.label.eq_ignore_ascii_case("cowork"));
    if !has_cowork {
        if let Some(w) = j.get("seven_day_cowork").and_then(window) {
            out.push(Product { label: "Cowork".into(), pct: w.pct });
        }
    }
    out.sort_by(|a, b| b.pct.total_cmp(&a.pct));
    out
}

impl Auth {
    pub fn new(data_dir: Option<PathBuf>, http: Box<dyn Http>) -> Self {
        Self::with_endpoints(data_dir, http, Endpoints::load())
    }

    pub fn with_endpoints(data_dir: Option<PathBuf>, http: Box<dyn Http>, endpoints: Endpoints) -> Self {
        Auth {
            http,
            endpoints,
            token_path: data_dir.unwrap_or_else(default_data_dir).join("auth.json"),
            tokens: None,
            pending: None,
            profile: None,
            unreadable: false,
            rate_limit: Vec::new(),
        }
    }

    fn load(&mut self) -> Option<&Tokens> {
        if self.tokens.is_none() {
            let raw = match read_private_secret(&self.token_path) {
                Ok(raw) => {
                    self.unreadable = false;
                    Some(raw)
                }
                Err(e) => {
                    self.unreadable = e.kind() != ErrorKind::NotFound;
                    None
                }
            };
            self.tokens = raw
                .and_then(|r| serde_json::from_str::<Tokens>(&r).ok())
                .filter(|t| !t.access_token.trim().is_empty());
        }
        self.tokens.as_ref()
    }

    fn save(&mut self, t: Tokens) -> Result<()> {
        let body = serde_json::to_string_pretty(&t)
            .map_err(|e| ApiError::new(0, format!("serialize tokens: {e}")))?;
        write_private_secret(&self.token_path, body.as_bytes())
            .map_err(|e| ApiError::new(0, format!("save credentials: {e}")))?;
        self.tokens = Some(t);
        Ok(())
    }

    pub fn clear(&mut self) {
        self.tokens = None;
        self.profile = None;
        self.unreadable = false;
        remove_private_secret(&self.token_path);
    }

    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }

    pub fn is_connected(&mut self) -> bool {
        self.load().is_some() || self.unreadable
    }

    pub fn begin(&mut self) -> String {
        let verifier = random_b64();
        let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
        let state = random_b64();
        let params = [
            ("code", "true"),
            ("client_id", self.endpoints.client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", self.endpoints.redirect_uri.as_str()),
            ("scope", SCOPE),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ];
        let query: Vec<String> = params
            .iter()
            .map(|(k, v)| format!("{k}={}", encode_uri_component(v)))
            .collect();
        let url = format!("{}?{}", self.endpoints.authorize_url, query.join("&"));
        self.pending = Some(Pending { verifier, state });
        url
    }

    pub fn complete(&mut self, pasted: &str) -> Result<()> {
        let raw = pasted.trim();
        if raw.is_empty() {
            return Err(ApiError::new(400, "empty code"));
        }
        if !raw.contains('#') {
            self.save(Tokens {
                access_token: raw.into(),
                refresh_token: None,
                expires_at: Some(now_ms() + 365 * 86_400_000),
            })?;
            self.pending = None;
            return Ok(());
        }
        let Some(pending) = &self.pending else {
            return Err(ApiError::new(0, "no pending auth"));
        };
        let (code, returned) = raw.split_once('#').unwrap_or((raw, ""));
        let returned = returned.split('#').next().unwrap_or("");
        if returned.is_empty() || returned != pending.state {
            return Err(ApiError::new(400, "state mismatch"));
        }
        let body = json!({
            "grant_type": "authorization_code",
            "code": code,
            "state": pending.state,
            "code_verifier": pending.verifier,
            "client_id": self.endpoints.client_id,
            "redirect_uri": self.endpoints.redirect_uri,
        });
        let res = self.http.post_json(&self.endpoints.token_url, &[("User-Agent", UA)], &body)?;
        if !res.ok() {
            let snippet: String = res.body.chars().take(150).collect();
            return Err(ApiError::new(res.status, format!("exchange {}: {snippet}", res.status)));
        }
        let j = res.json();
        let access_token = j["access_token"].as_str().unwrap_or("").trim().to_string();
        if access_token.is_empty() {
            return Err(ApiError::new(502, "empty access_token"));
        }
        self.save(Tokens {
            access_token,
            refresh_token: j["refresh_token"].as_str().map(str::to_string),
            expires_at: Some(now_ms() + j["expires_in"].as_i64().filter(|&s| s > 0).unwrap_or(3600) * 1000),
        })?;
        self.pending = None;
        Ok(())
    }

    fn refresh(&mut self) -> Result<()> {
        let Some(t) = self.load().cloned() else {
            return Err(ApiError::new(401, "no refresh token"));
        };
        let Some(refresh) = t.refresh_token.filter(|r| !r.is_empty()) else {
            return Err(ApiError::new(401, "no refresh token"));
        };
        let body = json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh,
            "client_id": self.endpoints.client_id,
        });
        let res = self.http.post_json(&self.endpoints.token_url, &[("User-Agent", UA)], &body)?;
        if !res.ok() {
            let dead = res.status == 400 || res.status == 403;
            return Err(ApiError::new(if dead { 401 } else { res.status }, "refresh failed"));
        }
        let j = res.json();
        let access_token = j["access_token"].as_str().unwrap_or("").trim().to_string();
        if access_token.is_empty() {
            return Err(ApiError::new(502, "empty access_token"));
        }
        self.save(Tokens {
            access_token,
            refresh_token: j["refresh_token"].as_str().map(str::to_string).or(Some(refresh)),
            expires_at: Some(now_ms() + j["expires_in"].as_i64().filter(|&s| s > 0).unwrap_or(3600) * 1000),
        })?;
        Ok(())
    }

    fn valid_token(&mut self) -> Result<String> {
        let unreadable = {
            let has = self.load().is_some();
            !has && self.unreadable
        };
        let Some(t) = self.load().cloned() else {
            return Err(if unreadable {
                ApiError::new(0, "token unreadable")
            } else {
                ApiError::new(401, "not connected")
            });
        };
        if t.expires_at.is_none_or(|at| at - now_ms() < 60_000) {
            self.refresh()?;
        }
        Ok(self.load().map(|t| t.access_token.clone()).unwrap_or_default())
    }

    fn api_get(&mut self, url: &str) -> Result<Response> {
        let token = self.valid_token()?;
        let bearer = format!("Bearer {token}");
        self.http.get(
            url,
            &[
                ("Authorization", &bearer),
                ("anthropic-beta", "oauth-2025-04-20"),
                ("anthropic-version", "2023-06-01"),
                ("User-Agent", UA),
            ],
        )
    }

    pub fn fetch_usage(&mut self) -> Result<Limits> {
        let url = self.endpoints.usage_url.clone();
        let mut res = self.api_get(&url)?;
        if res.status == 401 && self.refresh().is_ok() {
            res = self.api_get(&url)?;
        }
        if !res.ok() {
            let snippet: String = res.body.chars().take(150).collect();
            let retry_after = (res.status == 429)
                .then(|| parse_retry_after_ms(&res.headers, now_ms()))
                .flatten();
            return Err(ApiError::with_retry_after(
                res.status,
                format!("usage {}: {snippet}", res.status),
                retry_after,
            ));
        }
        let rl: Vec<(String, String)> = res
            .headers
            .iter()
            .filter_map(|(k, v)| k.strip_prefix("anthropic-ratelimit-").map(|k| (k.to_string(), v.clone())))
            .collect();
        if !rl.is_empty() {
            self.rate_limit = rl;
        }
        let j = res.json();
        Ok(limits(&j))
    }

    pub fn fetch_profile(&mut self) -> Result<Profile> {
        if let Some(p) = &self.profile {
            return Ok(p.clone());
        }
        let url = self.endpoints.profile_url.clone();
        let mut res = self.api_get(&url)?;
        if res.status == 401 && self.refresh().is_ok() {
            res = self.api_get(&url)?;
        }
        if !res.ok() {
            return Err(ApiError::new(res.status, format!("profile {}", res.status)));
        }
        let j = res.json();
        let a = &j["account"];
        let s = |k: &str| a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let flag = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
        let p = Profile {
            email: s("email"),
            name: s("display_name").or_else(|| s("full_name")),
            plan: if flag("has_claude_ultra") {
                Some("Ultra".into())
            } else if flag("has_claude_max") {
                Some("Max".into())
            } else if flag("has_claude_pro") {
                Some("Pro".into())
            } else {
                None
            },
        };
        self.profile = Some(p.clone());
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::config::DEFAULT_CLIENT_ID;
    use std::fs;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;

    #[derive(Clone, Debug)]
    struct Call {
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    }

    #[derive(Clone)]
    struct Route {
        status: u16,
        body: String,
        headers: Vec<(String, String)>,
    }

    fn ok(body: Value) -> Route {
        Route { status: 200, body: body.to_string(), headers: vec![] }
    }
    fn status(status: u16, body: &str) -> Route {
        Route { status, body: body.into(), headers: vec![] }
    }
    fn with_headers(status: u16, body: &str, headers: Vec<(String, String)>) -> Route {
        Route { status, body: body.into(), headers }
    }

    #[derive(Clone, Default)]
    struct Mock {
        routes: Arc<Mutex<Vec<(String, Route)>>>,
        calls: Arc<Mutex<Vec<Call>>>,
    }

    impl Mock {
        fn route(&self, frag: &str, r: Route) {
            self.routes.lock().unwrap().push((frag.into(), r));
        }
        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
        fn answer(&self, url: &str, headers: &[(&str, &str)], body: Value) -> Result<Response> {
            self.calls.lock().unwrap().push(Call {
                url: url.into(),
                headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                body,
            });
            let mut routes = self.routes.lock().unwrap();
            let pos = routes
                .iter()
                .position(|(f, _)| url.contains(f.as_str()))
                .unwrap_or_else(|| panic!("unrouted fetch: {url}"));
            let r = routes[pos].1.clone();
            if routes.iter().filter(|(f, _)| url.contains(f.as_str())).count() > 1 {
                routes.remove(pos);
            }
            Ok(Response { status: r.status, body: r.body, headers: r.headers })
        }
    }

    impl Http for Mock {
        fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Response> {
            self.answer(url, headers, body.clone())
        }
        fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
            self.answer(url, headers, Value::Null)
        }
    }

    struct Fx {
        _root: TempDir,
        auth: Auth,
        mock: Mock,
        path: PathBuf,
    }

    fn fx() -> Fx {
        let root = TempDir::new().unwrap();
        let dir = root.path().join("claudly");
        let mock = Mock::default();
        let auth = Auth::with_endpoints(Some(dir.clone()), Box::new(mock.clone()), Endpoints::default());
        Fx { _root: root, auth, mock, path: dir.join("auth.json") }
    }

    impl Fx {
        fn seed(&mut self, t: Value) {
            self.auth.clear();
            fs::create_dir_all(self.path.parent().unwrap()).unwrap();
            fs::write(&self.path, t.to_string()).unwrap();
        }
        fn saved(&self) -> Value {
            serde_json::from_str(&read_private_secret(&self.path).unwrap()).unwrap()
        }
    }

    fn live() -> Value {
        json!({"access_token": "tok-live", "refresh_token": "ref-1", "expires_at": now_ms() + 3_600_000})
    }
    fn expired() -> Value {
        json!({"access_token": "tok-old", "refresh_token": "ref-1", "expires_at": now_ms() - 1000})
    }

    fn param(url: &str, key: &str) -> String {
        url.split_once('?')
            .unwrap()
            .1
            .split('&')
            .find_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                (k == key).then(|| v.to_string())
            })
            .unwrap_or_default()
    }
    fn is_b64url(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }
    fn iso_in(ms: i64) -> String {
        chrono::DateTime::from_timestamp_millis(now_ms() + ms).unwrap().to_rfc3339()
    }

    #[test]
    fn carries_the_pkce_challenge_and_the_app_identity() {
        let mut f = fx();
        let url = f.auth.begin();
        assert!(url.starts_with("https://claude.ai/oauth/authorize?"));
        assert_eq!(param(&url, "response_type"), "code");
        assert_eq!(param(&url, "code_challenge_method"), "S256");
        assert_eq!(param(&url, "client_id"), DEFAULT_CLIENT_ID);
        assert!(param(&url, "redirect_uri").contains("platform.claude.com"));
        assert!(param(&url, "scope").contains("user%3Aprofile"));
        assert!(is_b64url(&param(&url, "code_challenge")));
        assert!(is_b64url(&param(&url, "state")));
    }

    #[test]
    fn the_challenge_is_the_sha256_of_the_verifier() {
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(b64url(&Sha256::digest(v.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn pasted_long_lived_token_skips_exchange() {
        let mut f = fx();
        f.auth.complete("  sk-ant-longlived  ").unwrap();
        assert!(f.mock.calls().is_empty());
        assert!(f.auth.is_connected());
        assert_eq!(f.saved()["access_token"], "sk-ant-longlived");
    }

    #[test]
    fn exchanges_code_and_matching_state_for_tokens() {
        let mut f = fx();
        f.mock.route("/oauth/token", ok(json!({"access_token": "A", "refresh_token": "R", "expires_in": 60})));
        let url = f.auth.begin();
        let state = param(&url, "state");
        f.auth.complete(&format!("the-code#{state}")).unwrap();
        let c = &f.mock.calls()[0];
        assert!(c.url.contains("platform.claude.com/v1/oauth/token"));
        assert_eq!(c.body["grant_type"], "authorization_code");
        assert_eq!(c.body["code"], "the-code");
        assert_eq!(c.body["state"], state);
        assert!(is_b64url(c.body["code_verifier"].as_str().unwrap()));
        let saved = f.saved();
        assert_eq!(saved["access_token"], "A");
        assert_eq!(saved["refresh_token"], "R");
        assert!(saved["expires_at"].as_i64().unwrap() > now_ms());
    }

    #[test]
    fn rejects_mismatched_or_empty_state_and_empty_access_token() {
        let mut f = fx();
        f.auth.begin();
        let err = f.auth.complete("the-code#wrong-state").unwrap_err();
        assert_eq!(err.status, 400);
        assert_eq!(err.message, "state mismatch");

        let err_empty = f.auth.complete("the-code#").unwrap_err();
        assert_eq!(err_empty.status, 400);
        assert_eq!(err_empty.message, "state mismatch");

        let mut f2 = fx();
        f2.mock.route("/oauth/token", ok(json!({"access_token": "", "refresh_token": "R"})));
        let url = f2.auth.begin();
        let state = param(&url, "state");
        let err2 = f2.auth.complete(&format!("the-code#{state}")).unwrap_err();
        assert_eq!(err2.status, 502);
        assert!(!f2.auth.is_connected());
    }

    #[test]
    fn tokens_debug_redacts_secrets() {
        let t = Tokens {
            access_token: "super-secret-access".into(),
            refresh_token: Some("super-secret-refresh".into()),
            expires_at: Some(12345),
        };
        let dbg = format!("{t:?}");
        assert!(!dbg.contains("super-secret-access"));
        assert!(!dbg.contains("super-secret-refresh"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn refreshes_expired_token_before_usage_call() {
        let mut f = fx();
        f.seed(expired());
        f.mock.route("/oauth/token", ok(json!({"access_token": "tok-new", "refresh_token": "ref-2", "expires_in": 3600})));
        f.mock.route(
            "/oauth/usage",
            ok(json!({
                "five_hour": {"utilization": 42, "resets_at": iso_in(3_600_000)},
                "seven_day": {"utilization": 15, "resets_at": iso_in(48 * 3_600_000)},
                "seven_day_opus": {"utilization": 3, "resets_at": null},
                "seven_day_breakdown": {"rows": [{"display_name": "Claude Code", "percent": 80.0}]}
            })),
        );
        let l = f.auth.fetch_usage().unwrap();
        assert_eq!(l.session.pct, 42.0);
        assert_eq!(l.week.pct, 15.0);
        assert_eq!(l.scoped.len(), 1);
        assert_eq!(l.scoped[0].label, "Opus");
        assert_eq!(l.by_product.len(), 1);
        assert_eq!(l.by_product[0].label, "Claude Code");
        assert_eq!(f.saved()["access_token"], "tok-new");
        let usage_call = f.mock.calls().into_iter().find(|c| c.url.contains("/oauth/usage")).unwrap();
        assert!(usage_call.headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer tok-new"));
        assert!(usage_call.headers.iter().any(|(k, v)| k == "anthropic-beta" && v == "oauth-2025-04-20"));
    }

    #[test]
    fn forces_refresh_once_on_401_and_retries_usage() {
        let mut f = fx();
        f.seed(live());
        f.mock.route("/oauth/usage", status(401, "expired early"));
        f.mock.route("/oauth/usage", ok(json!({"five_hour": {"utilization": 18, "resets_at": null}, "seven_day": {"utilization": 9, "resets_at": null}})));
        f.mock.route("/oauth/token", ok(json!({"access_token": "tok-refreshed", "refresh_token": "ref-2", "expires_in": 3600})));
        let l = f.auth.fetch_usage().unwrap();
        assert_eq!(l.session.pct, 18.0);
        assert_eq!(f.saved()["access_token"], "tok-refreshed");
    }

    #[test]
    fn parses_retry_after_header_on_429() {
        let mut f = fx();
        f.seed(live());
        f.mock.route(
            "/oauth/usage",
            with_headers(429, "slow down", vec![("Retry-After".into(), "120".into())]),
        );
        let err = f.auth.fetch_usage().unwrap_err();
        assert_eq!(err.status, 429);
        assert_eq!(err.retry_after_ms, Some(120_000));
    }

    #[test]
    fn rejected_refresh_maps_400_to_401() {
        let mut f = fx();
        f.seed(expired());
        f.mock.route("/oauth/token", status(400, "invalid_grant"));
        let err = f.auth.fetch_usage().unwrap_err();
        assert_eq!(err.status, 401);
    }

    #[test]
    fn fetches_and_caches_profile() {
        let mut f = fx();
        f.seed(live());
        f.mock.route(
            "/oauth/profile",
            ok(json!({"account": {"email": "a@b.com", "display_name": "Ana", "has_claude_max": true}})),
        );
        let p = f.auth.fetch_profile().unwrap();
        assert_eq!(p.email.as_deref(), Some("a@b.com"));
        assert_eq!(p.name.as_deref(), Some("Ana"));
        assert_eq!(p.plan.as_deref(), Some("Max"));
        let _ = f.auth.fetch_profile().unwrap();
        assert_eq!(f.mock.calls().len(), 1);
    }

    #[test]
    fn parses_seven_day_cowork_fallback_when_breakdown_omits_it() {
        let mut f = fx();
        f.seed(live());
        f.mock.route(
            "/oauth/usage",
            ok(json!({
                "five_hour": {"utilization": 20, "resets_at": null},
                "seven_day": {"utilization": 30, "resets_at": null},
                "seven_day_cowork": {"utilization": 16, "resets_at": null}
            })),
        );
        let l = f.auth.fetch_usage().unwrap();
        assert_eq!(l.by_product.len(), 1);
        assert_eq!(l.by_product[0].label, "Cowork");
        assert_eq!(l.by_product[0].pct, 16.0);
    }
}
