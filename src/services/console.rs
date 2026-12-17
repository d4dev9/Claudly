use chrono::{Duration as ChronoDuration, Utc};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::infra::config::Endpoints;
use crate::infra::http::{encode_uri_component, now_ms, parse_retry_after_ms, ApiError, Http, Ureq};
use crate::infra::storage::{read_private_secret, remove_private_secret, write_atomic, write_private_secret};
use crate::services::auth;
use std::fmt;

const API_VERSION: &str = "2023-06-01";
const POLL_MS: i64 = 5 * 60_000;
const MAX_BACKOFF_MS: i64 = 30 * 60_000;
const TICK: Duration = Duration::from_secs(5);
const MAX_PAGES: usize = 20;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct ConsoleKey {
    pub admin_key: String,
}

impl fmt::Debug for ConsoleKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConsoleKey").field("admin_key", &"[REDACTED]").finish()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConsoleModel {
    pub name: String,
    pub tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConsoleReport {
    pub total_cost_usd: f64,
    pub today_cost_usd: f64,
    pub total_tokens: u64,
    pub today_tokens: u64,
    pub models_family: Vec<ConsoleModel>,
    pub models_version: Vec<ConsoleModel>,
    pub cost_items: Vec<(String, f64)>,
    pub days: Vec<(String, u64)>,
    pub updated_at_secs: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ConnectState {
    #[default]
    Idle,
    Connecting,
    Failed(String),
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub connected: bool,
    pub report: Option<ConsoleReport>,
    pub retry_at: Option<Instant>,
    pub state: ConnectState,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Connect(String),
    Disconnect,
    Refresh,
}

pub type Shared = Arc<Mutex<Snapshot>>;

pub struct ConsoleClient {
    http: Box<dyn Http>,
    endpoints: Endpoints,
    key_path: PathBuf,
    key: Option<String>,
}

impl ConsoleClient {
    pub fn new(data_dir: Option<PathBuf>, http: Box<dyn Http>) -> Self {
        Self::with_endpoints(data_dir, http, Endpoints::load())
    }

    pub fn with_endpoints(data_dir: Option<PathBuf>, http: Box<dyn Http>, endpoints: Endpoints) -> Self {
        let dir = data_dir.unwrap_or_else(auth::default_data_dir);
        ConsoleClient {
            http,
            endpoints,
            key_path: dir.join("console-auth.json"),
            key: None,
        }
    }

    fn load_key(&mut self) -> Option<&str> {
        if self.key.is_none() {
            let parsed = read_private_secret(&self.key_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<ConsoleKey>(&raw).ok())
                .map(|k| k.admin_key)
                .filter(|k| !k.trim().is_empty());
            self.key = parsed;
        }
        self.key.as_deref()
    }

    pub fn is_connected(&mut self) -> bool {
        self.load_key().is_some()
    }

    pub fn save_key(&mut self, admin_key: &str) -> std::io::Result<()> {
        let trimmed = admin_key.trim().to_string();
        let body = serde_json::to_string_pretty(&ConsoleKey { admin_key: trimmed.clone() })
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        write_private_secret(&self.key_path, body.as_bytes())?;
        self.key = Some(trimmed);
        Ok(())
    }

    pub fn clear(&mut self) {
        self.key = None;
        remove_private_secret(&self.key_path);
    }

    fn get_paginated(&self, base_url: &str, api_key: &str) -> Result<Vec<Value>, ApiError> {
        let mut pages = Vec::new();
        let mut next_page: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let url = match &next_page {
                Some(tok) => format!("{base_url}&page={}", encode_uri_component(tok)),
                None => base_url.to_string(),
            };
            let res = self.http.get(&url, &[("x-api-key", api_key), ("anthropic-version", API_VERSION)])?;
            if !(200..300).contains(&res.status) {
                let snippet: String = res.body.chars().take(160).collect();
                let retry_after = (res.status == 429)
                    .then(|| parse_retry_after_ms(&res.headers, now_ms()))
                    .flatten();
                return Err(ApiError::with_retry_after(
                    res.status,
                    format!("HTTP {}: {snippet}", res.status),
                    retry_after,
                ));
            }
            let json: Value = serde_json::from_str(&res.body).unwrap_or(Value::Null);
            let has_more = json.get("has_more").and_then(Value::as_bool).unwrap_or(false);
            let cursor = json.get("next_page").and_then(Value::as_str).map(String::from);
            pages.push(json);
            if !has_more || cursor.is_none() {
                break;
            }
            next_page = cursor;
        }
        Ok(pages)
    }

    pub fn fetch_report_with_key(&self, api_key: &str) -> Result<ConsoleReport, ApiError> {
        let now_utc = Utc::now();
        let start_utc = (now_utc - ChronoDuration::days(29))
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        let end_utc = (now_utc + ChronoDuration::days(1))
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        let start_str = start_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let end_str = end_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let today_key = now_utc.format("%Y-%m-%d").to_string();

        let usage_url = format!(
            "{}?starting_at={start_str}&ending_at={end_str}&bucket_width=1d&group_by[]=model",
            self.endpoints.console_usage_url
        );
        let cost_url = format!(
            "{}?starting_at={start_str}&ending_at={end_str}&group_by[]=description",
            self.endpoints.console_cost_url
        );

        let usage_pages = self.get_paginated(&usage_url, api_key)?;
        let cost_pages = self.get_paginated(&cost_url, api_key)?;

        Ok(build_report(&usage_pages, &cost_pages, &today_key, now_ms() / 1000))
    }

    pub fn fetch_report(&mut self) -> Result<ConsoleReport, ApiError> {
        let Some(k) = self.load_key().map(str::to_string) else {
            return Err(ApiError::new(401, "not connected"));
        };
        self.fetch_report_with_key(&k)
    }
}

fn bucket_tokens(r: &Value) -> u64 {
    let u = |k: &str| r.get(k).and_then(Value::as_u64).unwrap_or(0);
    let cache_creation = r
        .get("cache_creation")
        .map(|cc| {
            cc.get("ephemeral_5m_input_tokens").and_then(Value::as_u64).unwrap_or(0)
                + cc.get("ephemeral_1h_input_tokens").and_then(Value::as_u64).unwrap_or(0)
        })
        .unwrap_or_else(|| u("cache_creation_input_tokens"));
    u("uncached_input_tokens") + u("input_tokens") + u("output_tokens") + u("cache_read_input_tokens") + cache_creation
}

fn parse_amount_usd(r: &Value) -> f64 {
    let raw = r
        .get("amount")
        .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()))
        .unwrap_or(0.0);
    raw / 100.0
}

fn group_console_models(by_raw: &BTreeMap<String, u64>, label: fn(&str) -> String) -> Vec<ConsoleModel> {
    let mut grouped: BTreeMap<String, u64> = BTreeMap::new();
    for (raw, &tokens) in by_raw {
        if tokens == 0 || claudly_core::is_internal_model(raw) {
            continue;
        }
        let name = if raw.is_empty() { "Unknown".to_string() } else { label(raw) };
        *grouped.entry(name).or_insert(0) += tokens;
    }
    let mut list: Vec<ConsoleModel> = grouped
        .into_iter()
        .map(|(name, tokens)| ConsoleModel { name, tokens })
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.tokens));
    list
}

fn build_report(usage_pages: &[Value], cost_pages: &[Value], today_key: &str, updated_at_secs: i64) -> ConsoleReport {
    let mut by_day: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_model: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_tokens: u64 = 0;

    for page in usage_pages {
        for bucket in page.get("data").and_then(Value::as_array).into_iter().flatten() {
            let date = bucket
                .get("starting_at")
                .and_then(Value::as_str)
                .and_then(|s| s.get(0..10))
                .unwrap_or("")
                .to_string();
            for res in bucket.get("results").and_then(Value::as_array).into_iter().flatten() {
                let tokens = bucket_tokens(res);
                if tokens == 0 {
                    continue;
                }
                total_tokens += tokens;
                if !date.is_empty() {
                    *by_day.entry(date.clone()).or_insert(0) += tokens;
                }
                let model = res.get("model").and_then(Value::as_str).unwrap_or("").to_string();
                *by_model.entry(model).or_insert(0) += tokens;
            }
        }
    }

    let mut total_cost_usd = 0.0_f64;
    let mut today_cost_usd = 0.0_f64;
    let mut by_desc: BTreeMap<String, f64> = BTreeMap::new();

    for page in cost_pages {
        for bucket in page.get("data").and_then(Value::as_array).into_iter().flatten() {
            let date = bucket
                .get("starting_at")
                .and_then(Value::as_str)
                .and_then(|s| s.get(0..10))
                .unwrap_or("");
            for res in bucket.get("results").and_then(Value::as_array).into_iter().flatten() {
                let usd = parse_amount_usd(res);
                total_cost_usd += usd;
                if date == today_key {
                    today_cost_usd += usd;
                }
                let desc = res
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("API")
                    .to_string();
                *by_desc.entry(desc).or_insert(0.0) += usd;
            }
        }
    }

    let today_tokens = by_day.get(today_key).copied().unwrap_or(0);
    let models_family = group_console_models(&by_model, claudly_core::family_label);
    let models_version = group_console_models(&by_model, claudly_core::version_label);
    let mut cost_items: Vec<(String, f64)> = by_desc.into_iter().filter(|(_, v)| *v > 0.0).collect();
    cost_items.sort_by(|a, b| b.1.total_cmp(&a.1));
    let days: Vec<(String, u64)> = by_day.into_iter().collect();

    ConsoleReport {
        total_cost_usd,
        today_cost_usd,
        total_tokens,
        today_tokens,
        models_family,
        models_version,
        cost_items,
        days,
        updated_at_secs,
    }
}

fn cache_path(dir: &Path) -> PathBuf {
    dir.join("console-cache.json")
}

fn load_cache(dir: &Path) -> Option<ConsoleReport> {
    serde_json::from_slice(&fs::read(cache_path(dir)).ok()?).ok()
}

fn save_cache(dir: &Path, report: &ConsoleReport) {
    if let Ok(body) = serde_json::to_vec(report) {
        let _ = write_atomic(&cache_path(dir), &body);
    }
}

pub fn spawn(ctx: egui::Context) -> (Shared, Sender<Command>) {
    let shared: Shared = Arc::default();
    let out = shared.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("console-poller".into())
        .spawn(move || Worker::new(ctx, out).run(rx))
        .expect("console poller thread");
    (shared, tx)
}

struct Worker {
    ctx: egui::Context,
    out: Shared,
    dir: PathBuf,
    client: ConsoleClient,
    next_poll: i64,
    backoff: i64,
    auth_fails: u32,
}

impl Worker {
    fn new(ctx: egui::Context, out: Shared) -> Self {
        let dir = auth::default_data_dir();
        let mut client = ConsoleClient::new(Some(dir.clone()), Box::new(Ureq::default()));
        let connected = client.is_connected();
        let cached = if connected { load_cache(&dir) } else { None };
        if let Ok(mut s) = out.lock() {
            s.connected = connected;
            s.report = cached;
        }
        Worker {
            ctx,
            out,
            dir,
            client,
            next_poll: now_ms(),
            backoff: POLL_MS,
            auth_fails: 0,
        }
    }

    fn set_state(&self, state: ConnectState) {
        if let Ok(mut s) = self.out.lock() {
            s.state = state;
        }
        self.ctx.request_repaint();
    }

    fn handle(&mut self, cmd: Command) {
        match cmd {
            Command::Connect(raw_key) => {
                let key = raw_key.trim().to_string();
                if key.is_empty() {
                    self.set_state(ConnectState::Failed("Admin API key is empty".into()));
                    return;
                }
                self.set_state(ConnectState::Connecting);
                match self.client.fetch_report_with_key(&key) {
                    Ok(report) => {
                        if let Err(e) = self.client.save_key(&key) {
                            self.set_state(ConnectState::Failed(format!("save credentials: {e}")));
                            return;
                        }
                        save_cache(&self.dir, &report);
                        self.backoff = POLL_MS;
                        self.next_poll = now_ms() + self.backoff;
                        self.auth_fails = 0;
                        if let Ok(mut s) = self.out.lock() {
                            s.connected = true;
                            s.report = Some(report);
                            s.retry_at = None;
                            s.state = ConnectState::Idle;
                            s.error = None;
                        }
                    }
                    Err(e) => {
                        self.set_state(ConnectState::Failed(e.message));
                    }
                }
            }
            Command::Disconnect => {
                self.client.clear();
                let _ = fs::remove_file(cache_path(&self.dir));
                self.auth_fails = 0;
                self.backoff = POLL_MS;
                if let Ok(mut s) = self.out.lock() {
                    s.connected = false;
                    s.report = None;
                    s.retry_at = None;
                    s.state = ConnectState::Idle;
                    s.error = None;
                }
            }
            Command::Refresh => {
                self.next_poll = now_ms();
                self.tick();
                return;
            }
        }
        self.ctx.request_repaint();
    }

    fn tick(&mut self) {
        if !self.client.is_connected() || now_ms() < self.next_poll {
            return;
        }
        match self.client.fetch_report() {
            Ok(report) => {
                self.auth_fails = 0;
                self.backoff = POLL_MS;
                self.next_poll = now_ms() + self.backoff;
                save_cache(&self.dir, &report);
                if let Ok(mut s) = self.out.lock() {
                    s.connected = true;
                    s.report = Some(report);
                    s.retry_at = None;
                    s.error = None;
                }
            }
            Err(e) if e.status == 429 => {
                self.backoff = match e.retry_after_ms {
                    Some(ms) => ms.clamp(1_000, MAX_BACKOFF_MS),
                    None => (self.backoff * 2).min(MAX_BACKOFF_MS),
                };
                let now = now_ms();
                self.next_poll = now + self.backoff;
                if let Ok(mut s) = self.out.lock() {
                    s.retry_at = Some(Instant::now() + Duration::from_millis(self.backoff as u64));
                }
            }
            Err(e) if e.status == 401 || e.status == 403 => {
                self.auth_fails += 1;
                self.next_poll = now_ms() + POLL_MS;
                if self.auth_fails >= 2 {
                    self.client.clear();
                    self.auth_fails = 0;
                    if let Ok(mut s) = self.out.lock() {
                        s.connected = false;
                        s.report = None;
                        s.error = Some(e.message);
                    }
                }
            }
            Err(e) => {
                self.next_poll = now_ms() + POLL_MS;
                if let Ok(mut s) = self.out.lock() {
                    s.error = Some(e.message);
                }
            }
        }
        self.ctx.request_repaint();
    }

    fn run(&mut self, rx: Receiver<Command>) {
        self.tick();
        loop {
            match rx.recv_timeout(TICK) {
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::http::{Response, Result as HttpResult};
    use serde_json::json;
    use tempfile::TempDir;

    type RecordedCall = (String, Vec<(String, String)>);

    #[derive(Clone, Default)]
    struct Mock {
        routes: Arc<Mutex<Vec<(String, u16, String)>>>,
        calls: Arc<Mutex<Vec<RecordedCall>>>,
    }

    impl Mock {
        fn route(&self, frag: &str, status: u16, body: Value) {
            self.routes.lock().unwrap().push((frag.into(), status, body.to_string()));
        }
        fn calls(&self) -> Vec<RecordedCall> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Http for Mock {
        fn post_json(&self, _url: &str, _headers: &[(&str, &str)], _body: &Value) -> HttpResult<Response> {
            Err(ApiError::new(405, "unexpected post"))
        }
        fn get(&self, url: &str, headers: &[(&str, &str)]) -> HttpResult<Response> {
            self.calls.lock().unwrap().push((
                url.to_string(),
                headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ));
            let routes = self.routes.lock().unwrap();
            let (_, status, body) = routes
                .iter()
                .find(|(f, _, _)| url.contains(f.as_str()))
                .unwrap_or_else(|| panic!("unrouted: {url}"));
            Ok(Response { status: *status, body: body.clone(), headers: vec![] })
        }
    }

    #[test]
    fn parses_usage_and_cost_reports_with_pagination() {
        let root = TempDir::new().unwrap();
        let mock = Mock::default();
        mock.route(
            "page=p2%26x%3D1",
            200,
            json!({
                "data": [{
                    "starting_at": "2026-12-13T00:00:00Z",
                    "results": [{
                        "model": "claude-haiku-4-5-20251001",
                        "uncached_input_tokens": 1000,
                        "output_tokens": 500,
                        "cache_read_input_tokens": 0,
                        "cache_creation": { "ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0 }
                    }]
                }],
                "has_more": false,
                "next_page": null
            }),
        );
        mock.route(
            "usage_report/messages",
            200,
            json!({
                "data": [{
                    "starting_at": "2026-12-12T00:00:00Z",
                    "results": [{
                        "model": "claude-sonnet-5-20260101",
                        "uncached_input_tokens": 10000,
                        "output_tokens": 2000,
                        "cache_read_input_tokens": 5000,
                        "cache_creation": { "ephemeral_5m_input_tokens": 1000, "ephemeral_1h_input_tokens": 500 }
                    }]
                }],
                "has_more": true,
                "next_page": "p2&x=1"
            }),
        );
        mock.route(
            "cost_report",
            200,
            json!({
                "data": [{
                    "starting_at": "2026-12-12T00:00:00Z",
                    "results": [
                        { "description": "Claude Sonnet 5 Usage", "amount": "1250.50", "currency": "USD" },
                        { "description": "Claude Haiku 4.5 Usage", "amount": "249.50", "currency": "USD" }
                    ]
                }],
                "has_more": false,
                "next_page": null
            }),
        );

        let client = ConsoleClient::with_endpoints(Some(root.path().to_path_buf()), Box::new(mock.clone()), Endpoints::default());
        let report = client.fetch_report_with_key("sk-ant-admin-test").unwrap();

        assert_eq!(report.total_tokens, 20_000);
        assert!((report.total_cost_usd - 15.0).abs() < 1e-6);
        assert_eq!(report.models_family.len(), 2);
        assert_eq!(report.models_family[0].name, "Sonnet");
        assert_eq!(report.models_family[0].tokens, 18_500);
        assert_eq!(report.cost_items[0].0, "Claude Sonnet 5 Usage");
        assert!((report.cost_items[0].1 - 12.505).abs() < 1e-6);
        let calls = mock.calls();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].1.iter().any(|(k, v)| k == "x-api-key" && v == "sk-ant-admin-test"));
    }

    #[test]
    fn rejects_invalid_admin_key() {
        let root = TempDir::new().unwrap();
        let mock = Mock::default();
        mock.route("usage_report/messages", 401, json!({"error": {"message": "invalid api key"}}));
        let client = ConsoleClient::with_endpoints(Some(root.path().to_path_buf()), Box::new(mock), Endpoints::default());
        let err = client.fetch_report_with_key("sk-ant-bad").unwrap_err();
        assert_eq!(err.status, 401);
    }

    #[test]
    fn console_key_debug_redacts_secret() {
        let k = ConsoleKey { admin_key: "sk-ant-admin-top-secret".into() };
        let dbg = format!("{k:?}");
        assert!(!dbg.contains("sk-ant-admin-top-secret"));
        assert!(dbg.contains("[REDACTED]"));
    }
}
