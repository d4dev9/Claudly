use crate::infra::http::is_safe_https_url;
use crate::infra::storage::write_atomic;
use serde_json::{json, Value};
use std::path::PathBuf;

pub const DEFAULT_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
pub const DEFAULT_REDIRECT: &str = "https://platform.claude.com/oauth/code/callback";
pub const DEFAULT_AUTHORIZE: &str = "https://claude.ai/oauth/authorize";
pub const DEFAULT_TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
pub const DEFAULT_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
pub const DEFAULT_PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";
pub const DEFAULT_CONSOLE_USAGE_URL: &str = "https://api.anthropic.com/v1/organizations/usage_report/messages";
pub const DEFAULT_CONSOLE_COST_URL: &str = "https://api.anthropic.com/v1/organizations/cost_report";

#[derive(Clone, Debug, PartialEq)]
pub struct Endpoints {
    pub client_id: String,
    pub redirect_uri: String,
    pub authorize_url: String,
    pub token_url: String,
    pub usage_url: String,
    pub profile_url: String,
    pub console_usage_url: String,
    pub console_cost_url: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            client_id: DEFAULT_CLIENT_ID.into(),
            redirect_uri: DEFAULT_REDIRECT.into(),
            authorize_url: DEFAULT_AUTHORIZE.into(),
            token_url: DEFAULT_TOKEN_URL.into(),
            usage_url: DEFAULT_USAGE_URL.into(),
            profile_url: DEFAULT_PROFILE_URL.into(),
            console_usage_url: DEFAULT_CONSOLE_USAGE_URL.into(),
            console_cost_url: DEFAULT_CONSOLE_COST_URL.into(),
        }
    }
}

impl Endpoints {
    pub fn from_json(v: &Value) -> Self {
        let d = Endpoints::default();
        let pick = |k: &str, fallback: String| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(fallback)
        };
        let pick_url = |k: &str, fallback: String| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| is_safe_https_url(s))
                .map(String::from)
                .unwrap_or(fallback)
        };
        Endpoints {
            client_id: pick("client_id", d.client_id),
            redirect_uri: pick_url("redirect_uri", d.redirect_uri),
            authorize_url: pick_url("authorize_url", d.authorize_url),
            token_url: pick_url("token_url", d.token_url),
            usage_url: pick_url("usage_url", d.usage_url),
            profile_url: pick_url("profile_url", d.profile_url),
            console_usage_url: pick_url("console_usage_url", d.console_usage_url),
            console_cost_url: pick_url("console_cost_url", d.console_cost_url),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "client_id": self.client_id,
            "redirect_uri": self.redirect_uri,
            "authorize_url": self.authorize_url,
            "token_url": self.token_url,
            "usage_url": self.usage_url,
            "profile_url": self.profile_url,
            "console_usage_url": self.console_usage_url,
            "console_cost_url": self.console_cost_url,
        })
    }

    pub fn with_env_overrides(self) -> Self {
        let env_or = |var: &str, current: String| {
            std::env::var(var)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(current)
        };
        let env_url = |var: &str, current: String| {
            std::env::var(var)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| is_safe_https_url(s))
                .unwrap_or(current)
        };
        Endpoints {
            client_id: env_or("CLAUDLY_CLIENT_ID", self.client_id),
            redirect_uri: env_url("CLAUDLY_REDIRECT_URI", self.redirect_uri),
            authorize_url: env_url("CLAUDLY_AUTHORIZE_URL", self.authorize_url),
            token_url: env_url("CLAUDLY_TOKEN_URL", self.token_url),
            usage_url: env_url("CLAUDLY_USAGE_URL", self.usage_url),
            profile_url: env_url("CLAUDLY_PROFILE_URL", self.profile_url),
            console_usage_url: env_url("CLAUDLY_CONSOLE_USAGE_URL", self.console_usage_url),
            console_cost_url: env_url("CLAUDLY_CONSOLE_COST_URL", self.console_cost_url),
        }
    }

    pub fn load() -> Self {
        Config::load().endpoints.with_env_overrides()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Language {
    Auto,
    Spanish,
    English,
}

impl Language {
    pub fn is_spanish(self) -> bool {
        match self {
            Language::Spanish => true,
            Language::English => false,
            Language::Auto => sys_locale::get_locale().map(|l| l.to_lowercase().starts_with("es")).unwrap_or(false),
        }
    }

    fn code(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Spanish => "es",
            Language::English => "en",
        }
    }
    fn from_code(s: &str) -> Language {
        match s {
            "es" => Language::Spanish,
            "en" => Language::English,
            _ => Language::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Theme {
    Dark,
    Light,
    Glass,
    Gradient,
}

impl Theme {
    fn code(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::Glass => "glass",
            Theme::Gradient => "gradient",
        }
    }
    fn from_code(s: &str) -> Theme {
        match s {
            "light" => Theme::Light,
            "glass" => Theme::Glass,
            "gradient" => Theme::Gradient,
            _ => Theme::Dark,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub theme: Theme,
    pub group_models: bool,
    pub language: Language,
    pub timezone: Option<String>,
    pub plan_view: bool,
    pub chart_bars: bool,
    pub console_source: bool,
    pub always_on_top: bool,
    pub plan_alerts: bool,
    pub window_pos: Option<[f32; 2]>,
    pub endpoints: Endpoints,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: Theme::Dark,
            group_models: true,
            language: Language::Auto,
            timezone: None,
            plan_view: false,
            chart_bars: false,
            console_source: true,
            always_on_top: false,
            plan_alerts: true,
            window_pos: None,
            endpoints: Endpoints::default(),
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("Claudly").join("config.json"))
    }

    pub fn load() -> Config {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Config {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        Config {
            theme: Theme::from_code(v["theme"].as_str().unwrap_or("dark")),
            group_models: v["group_models"].as_bool().unwrap_or(true),
            language: Language::from_code(v["language"].as_str().unwrap_or("auto")),
            timezone: v["timezone"].as_str().filter(|s| *s != "auto" && !s.is_empty()).map(String::from),
            plan_view: v["plan_view"].as_bool().unwrap_or(false),
            chart_bars: v["chart_bars"].as_bool().unwrap_or(false),
            console_source: v["console_source"].as_bool().unwrap_or(true),
            always_on_top: v["always_on_top"].as_bool().unwrap_or(false),
            plan_alerts: v["plan_alerts"].as_bool().unwrap_or(true),
            window_pos: parse_window_pos(&v["window_pos"]),
            endpoints: Endpoints::from_json(&v["endpoints"]),
        }
    }

    pub fn to_json(&self) -> String {
        let mut obj = json!({
            "theme": self.theme.code(),
            "group_models": self.group_models,
            "language": self.language.code(),
            "timezone": self.timezone.as_deref().unwrap_or("auto"),
            "plan_view": self.plan_view,
            "chart_bars": self.chart_bars,
            "console_source": self.console_source,
            "always_on_top": self.always_on_top,
            "plan_alerts": self.plan_alerts,
        });
        if let Some([x, y]) = self.window_pos {
            obj["window_pos"] = json!([x, y]);
        }
        if self.endpoints != Endpoints::default() {
            obj["endpoints"] = self.endpoints.to_json();
        }
        serde_json::to_string_pretty(&obj).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("sin carpeta de configuración"))?;
        write_atomic(&path, self.to_json().as_bytes())
    }
}

fn parse_window_pos(v: &Value) -> Option<[f32; 2]> {
    let arr = v.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let x = arr[0].as_f64()? as f32;
    let y = arr[1].as_f64()? as f32;
    if !x.is_finite() || !y.is_finite() || !(-4000.0..=10000.0).contains(&x) || !(-4000.0..=10000.0).contains(&y) {
        return None;
    }
    Some([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_broken_file_uses_defaults() {
        for text in ["", "{ no es json", "{}"] {
            let c = Config::from_json(text);
            assert!(c.group_models);
            assert_eq!(c.language, Language::Auto);
            assert!(c.timezone.is_none());
            assert!(!c.plan_view && !c.chart_bars);
            assert!(c.console_source);
            assert!(!c.always_on_top);
            assert!(c.plan_alerts);
            assert!(c.window_pos.is_none());
            assert_eq!(c.endpoints, Endpoints::default());
        }
    }

    #[test]
    fn roundtrip_keeps_the_choice() {
        let endpoints = Endpoints {
            usage_url: "https://mi-endpoint.local/usage".into(),
            ..Default::default()
        };
        let c = Config {
            theme: Theme::Light,
            group_models: false,
            language: Language::English,
            timezone: Some("Europe/Madrid".into()),
            plan_view: true,
            chart_bars: true,
            console_source: false,
            always_on_top: true,
            plan_alerts: false,
            window_pos: Some([120.0, 240.0]),
            endpoints,
        };
        let r = Config::from_json(&c.to_json());
        assert!(!r.group_models);
        assert_eq!(r.language, Language::English);
        assert_eq!(r.timezone.as_deref(), Some("Europe/Madrid"));
        assert!(r.plan_view && r.chart_bars);
        assert!(!r.console_source);
        assert!(r.always_on_top);
        assert!(!r.plan_alerts);
        assert_eq!(r.window_pos, Some([120.0, 240.0]));
        assert_eq!(r.endpoints.usage_url, "https://mi-endpoint.local/usage");
    }

    #[test]
    fn rejects_non_https_endpoint_overrides() {
        let text = json!({
            "endpoints": {
                "authorize_url": "file:///C:/Windows/System32/calc.exe",
                "usage_url": "http://insecure.example.com/usage",
                "token_url": "https://valid.example.com/token"
            }
        })
        .to_string();
        let c = Config::from_json(&text);
        assert_eq!(c.endpoints.authorize_url, DEFAULT_AUTHORIZE);
        assert_eq!(c.endpoints.usage_url, DEFAULT_USAGE_URL);
        assert_eq!(c.endpoints.token_url, "https://valid.example.com/token");
    }
}
