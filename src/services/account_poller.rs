use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::infra::http::{is_safe_https_url, now_ms, Ureq};
use crate::infra::storage::write_atomic;
use crate::services::auth::{self, Auth, Limits, Profile};

const TICK: Duration = Duration::from_secs(4);
const FLOOR_MS: i64 = 90_000;
const HEARTBEAT_MS: i64 = 5 * 60_000;
const MAX_BACKOFF_MS: i64 = 30 * 60_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Login {
    #[default]
    Idle,
    AwaitingCode,
    Connecting,
    Failed(String),
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub connected: bool,
    pub limits: Option<Limits>,
    pub limits_at: Option<Instant>,
    pub fetched_at_secs: Option<i64>,
    pub profile: Option<Profile>,
    pub retry_at: Option<Instant>,
    pub login: Login,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    BeginLogin,
    CompleteLogin(String),
    CancelLogin,
    Logout,
    Tokens(u64),
}

pub type Shared = Arc<Mutex<Snapshot>>;

pub fn spawn(ctx: egui::Context) -> (Shared, Sender<Command>) {
    let shared: Shared = Arc::default();
    let out = shared.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("account-poller".into())
        .spawn(move || Worker::new(ctx, out).run(rx))
        .expect("account poller thread");
    (shared, tx)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Read,
    Throttled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct Schedule {
    last_poll: Option<i64>,
    next: i64,
    pub backoff: i64,
    throttled: bool,
    last_tokens: Option<u64>,
}

impl Schedule {
    pub fn new(now: i64, saved: Option<&Cache>) -> Self {
        let fresh = Schedule {
            last_poll: None,
            next: now,
            backoff: HEARTBEAT_MS,
            throttled: false,
            last_tokens: None,
        };
        let Some(c) = saved else { return fresh };
        if let Some(until) = c.retry_at.filter(|&t| t > now) {
            return Schedule {
                last_poll: Some(c.polled_at),
                next: until,
                backoff: c.backoff.max(HEARTBEAT_MS),
                throttled: true,
                last_tokens: None,
            };
        }
        if now - c.polled_at < FLOOR_MS {
            return Schedule {
                last_poll: Some(c.polled_at),
                next: c.polled_at + FLOOR_MS,
                ..fresh
            };
        }
        fresh
    }

    pub fn due(&mut self, now: i64, tokens: u64) -> bool {
        let grew = self.last_tokens.is_some_and(|t| tokens > t);
        self.last_tokens = Some(tokens);
        let floor_passed = self.last_poll.is_none_or(|t| now - t >= FLOOR_MS);
        now >= self.next || (grew && floor_passed && !self.throttled)
    }

    pub fn polled(&mut self, now: i64, outcome: Outcome, retry_after_ms: Option<i64>) {
        self.last_poll = Some(now);
        self.throttled = outcome == Outcome::Throttled;
        self.backoff = match outcome {
            Outcome::Read => HEARTBEAT_MS,
            Outcome::Throttled => match retry_after_ms {
                Some(ms) => ms.clamp(1_000, MAX_BACKOFF_MS),
                None => (self.backoff * 2).min(MAX_BACKOFF_MS),
            },
            Outcome::Failed => self.backoff,
        };
        self.next = now + self.backoff;
    }

    pub fn next_at(&self) -> i64 {
        self.next
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cache {
    pub polled_at: i64,
    pub fetched_at: Option<i64>,
    pub limits: Option<Limits>,
    pub profile: Option<Profile>,
    pub retry_at: Option<i64>,
    pub backoff: i64,
}

fn cache_path(dir: &Path) -> PathBuf {
    dir.join("limits-cache.json")
}

fn load_cache(dir: &Path) -> Option<Cache> {
    serde_json::from_slice(&std::fs::read(cache_path(dir)).ok()?).ok()
}

fn save_cache(dir: &Path, c: &Cache) {
    if let Ok(body) = serde_json::to_vec(c) {
        let _ = write_atomic(&cache_path(dir), &body);
    }
}

fn instant_at(epoch_ms: i64, now: i64) -> Instant {
    let ago = Duration::from_millis((now - epoch_ms).max(0) as u64);
    Instant::now().checked_sub(ago).unwrap_or_else(Instant::now)
}

pub fn open_url(url: &str) {
    if !is_safe_https_url(url) {
        return;
    }
    #[cfg(target_os = "macos")]
    let (cmd, args) = ("open", vec![url]);
    #[cfg(target_os = "windows")]
    let (cmd, args) = ("rundll32", vec!["url.dll,FileProtocolHandler", url]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let (cmd, args) = ("xdg-open", vec![url]);
    let _ = std::process::Command::new(cmd).args(args).spawn();
}

struct Worker {
    ctx: egui::Context,
    out: Shared,
    dir: PathBuf,
    auth: Auth,
    cache: Cache,
    schedule: Schedule,
    profile: Option<Profile>,
    auth_fails: u32,
    latest_tokens: u64,
}

impl Worker {
    fn new(ctx: egui::Context, out: Shared) -> Self {
        let dir = auth::default_data_dir();
        let mut auth_client = Auth::new(Some(dir.clone()), Box::new(Ureq::default()));
        let cache = load_cache(&dir).unwrap_or_default();
        let profile = cache.profile.clone();
        let now = now_ms();
        let schedule = Schedule::new(now, Some(&cache).filter(|c| c.polled_at > 0));
        let connected = auth_client.is_connected();

        if let Ok(mut s) = out.lock() {
            s.connected = connected;
            s.limits = cache.limits.clone().filter(|_| cache.fetched_at.is_some());
            s.limits_at = cache.fetched_at.map(|at| instant_at(at, now));
            s.fetched_at_secs = cache.fetched_at.map(|ms| ms / 1000);
            s.retry_at = cache
                .retry_at
                .filter(|&t| t > now)
                .map(|t| Instant::now() + Duration::from_millis((t - now) as u64));
            s.profile = profile.clone();
        }

        Worker {
            ctx,
            out,
            dir,
            auth: auth_client,
            cache,
            schedule,
            profile,
            auth_fails: 0,
            latest_tokens: 0,
        }
    }

    fn set_login(&self, login: Login) {
        if let Ok(mut s) = self.out.lock() {
            s.login = login;
        }
        self.ctx.request_repaint();
    }

    fn handle(&mut self, cmd: Command) {
        match cmd {
            Command::Tokens(t) => {
                self.latest_tokens = t;
                return;
            }
            Command::BeginLogin => {
                open_url(&self.auth.begin());
                self.set_login(Login::AwaitingCode);
            }
            Command::CancelLogin => {
                self.auth.cancel_pending();
                self.set_login(Login::Idle);
            }
            Command::CompleteLogin(code) => {
                self.set_login(Login::Connecting);
                match self.auth.complete(&code) {
                    Ok(()) => {
                        self.set_login(Login::Idle);
                        self.cache = Cache::default();
                        self.schedule = Schedule::new(now_ms(), None);
                        self.profile = self.auth.fetch_profile().ok();
                        if let Ok(mut s) = self.out.lock() {
                            s.profile = self.profile.clone();
                            s.connected = true;
                            s.retry_at = None;
                        }
                        self.tick();
                    }
                    Err(e) => self.set_login(Login::Failed(e.message)),
                }
            }
            Command::Logout => {
                self.auth.clear();
                self.cache = Cache::default();
                let _ = std::fs::remove_file(cache_path(&self.dir));
                self.profile = None;
                self.auth_fails = 0;
                if let Ok(mut s) = self.out.lock() {
                    s.connected = false;
                    s.limits = None;
                    s.limits_at = None;
                    s.fetched_at_secs = None;
                    s.profile = None;
                    s.retry_at = None;
                    s.login = Login::Idle;
                }
            }
        }
        self.ctx.request_repaint();
    }

    fn lose_access(&mut self) {
        self.auth.clear();
        self.auth_fails = 0;
        if let Ok(mut s) = self.out.lock() {
            s.connected = false;
            s.limits = None;
            s.limits_at = None;
            s.fetched_at_secs = None;
        }
    }

    fn tick(&mut self) {
        let connected = self.auth.is_connected();
        let mut fresh = None;
        let mut retry_at = None;
        let mut fetched_at_secs = None;

        if connected && self.schedule.due(now_ms(), self.latest_tokens) {
            let mut retry_after_ms = None;
            let outcome = match self.auth.fetch_usage() {
                Ok(l) => {
                    fresh = Some(l);
                    Outcome::Read
                }
                Err(e) if e.status == 429 => {
                    retry_after_ms = e.retry_after_ms;
                    Outcome::Throttled
                }
                Err(e) if e.status == 401 => {
                    self.auth_fails += 1;
                    if self.auth_fails >= 2 {
                        self.lose_access();
                    }
                    Outcome::Failed
                }
                Err(_) => Outcome::Failed,
            };
            if outcome == Outcome::Read {
                self.auth_fails = 0;
            }
            let now = now_ms();
            self.schedule.polled(now, outcome, retry_after_ms);
            if self.profile.is_none() && self.auth.is_connected() {
                self.profile = self.auth.fetch_profile().ok();
            }
            let c = &mut self.cache;
            c.polled_at = now;
            c.profile = self.profile.clone();
            c.backoff = self.schedule.backoff;
            c.retry_at = None;
            if let Some(l) = &fresh {
                c.limits = Some(l.clone());
                c.fetched_at = Some(now);
                fetched_at_secs = Some(now / 1000);
            }
            if outcome == Outcome::Throttled {
                c.retry_at = Some(self.schedule.next_at());
                retry_at = Some(Instant::now() + Duration::from_millis((self.schedule.next_at() - now).max(0) as u64));
            }
            save_cache(&self.dir, &self.cache);
        }

        let still_connected = self.auth.is_connected();
        if let Ok(mut s) = self.out.lock() {
            s.connected = still_connected;
            if let Some(l) = fresh {
                s.limits = Some(l);
                s.limits_at = Some(Instant::now());
                s.fetched_at_secs = fetched_at_secs;
                s.retry_at = None;
            } else if retry_at.is_some() {
                s.retry_at = retry_at;
            }
            if !still_connected {
                s.limits = None;
                s.limits_at = None;
                s.fetched_at_secs = None;
            }
            if self.profile.is_some() {
                s.profile = self.profile.clone();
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

    #[test]
    fn schedule_respects_floor_and_token_growth() {
        let mut s = Schedule::new(1_000_000, None);
        assert!(s.due(1_000_000, 100));
        s.polled(1_000_000, Outcome::Read, None);
        assert!(!s.due(1_000_000 + 30_000, 200));
        assert!(s.due(1_000_000 + FLOOR_MS, 250));
    }

    #[test]
    fn schedule_backs_off_exponentially_on_429() {
        let mut s = Schedule::new(0, None);
        s.polled(0, Outcome::Throttled, None);
        assert_eq!(s.backoff, HEARTBEAT_MS * 2);
        assert_eq!(s.next_at(), HEARTBEAT_MS * 2);
        assert!(!s.due(HEARTBEAT_MS, 9999));
        s.polled(s.next_at(), Outcome::Throttled, None);
        assert_eq!(s.backoff, (HEARTBEAT_MS * 4).min(MAX_BACKOFF_MS));
    }

    #[test]
    fn schedule_honors_retry_after_header() {
        let mut s = Schedule::new(10_000, None);
        s.polled(10_000, Outcome::Throttled, Some(45_000));
        assert_eq!(s.backoff, 45_000);
        assert_eq!(s.next_at(), 55_000);
    }
}
