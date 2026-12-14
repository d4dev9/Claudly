use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_write)
            .saturating_add(self.cache_read)
    }
    fn add(&mut self, o: &Usage) {
        self.input = self.input.saturating_add(o.input);
        self.output = self.output.saturating_add(o.output);
        self.cache_write = self.cache_write.saturating_add(o.cache_write);
        self.cache_read = self.cache_read.saturating_add(o.cache_read);
    }
}

pub fn price_per_million(model: &str) -> Option<[f64; 4]> {
    let m = model.to_lowercase();
    if m.contains("opus-4-6") || m.contains("opus-4-5") {
        Some([5.0, 25.0, 6.25, 0.5])
    } else if m.contains("opus-4") || m.contains("3-opus") {
        Some([15.0, 75.0, 18.75, 1.5])
    } else if m.contains("sonnet-5") {
        Some([2.0, 10.0, 2.5, 0.2])
    } else if m.contains("sonnet-4") || m.contains("3-7-sonnet") || m.contains("3-5-sonnet") {
        Some([3.0, 15.0, 3.75, 0.3])
    } else if m.contains("haiku-4-5") {
        Some([1.0, 5.0, 1.25, 0.1])
    } else if m.contains("3-5-haiku") {
        Some([0.8, 4.0, 1.0, 0.08])
    } else if m.contains("3-haiku") {
        Some([0.25, 1.25, 0.3, 0.03])
    } else {
        None
    }
}

pub fn cost_usd(model: &str, u: &Usage) -> Option<f64> {
    let p = price_per_million(model)?;
    let m = 1_000_000.0;
    Some(
        u.input as f64 / m * p[0]
            + u.output as f64 / m * p[1]
            + u.cache_write as f64 / m * p[2]
            + u.cache_read as f64 / m * p[3],
    )
}

static TIMEZONE: std::sync::RwLock<Option<chrono_tz::Tz>> = std::sync::RwLock::new(None);

pub fn set_timezone(tz: Option<chrono_tz::Tz>) {
    if let Ok(mut g) = TIMEZONE.write() {
        *g = tz;
    }
}

fn configured_tz() -> Option<chrono_tz::Tz> {
    TIMEZONE.read().ok().and_then(|g| *g)
}

pub fn today_date() -> chrono::NaiveDate {
    match configured_tz() {
        Some(tz) => chrono::Utc::now().with_timezone(&tz).date_naive(),
        None => chrono::Local::now().date_naive(),
    }
}

#[derive(Debug, PartialEq)]
pub struct Record {
    pub message_id: Option<String>,
    pub model: String,
    pub date: String,
    pub usage: Usage,
}

pub fn parse_line(line: &str) -> Option<Record> {
    let v: Value = serde_json::from_str(line).ok()?;
    let msg = v.get("message")?;
    let usage = msg.get("usage")?;
    let model = msg.get("model")?.as_str()?.to_string();
    let ts = v.get("timestamp")?.as_str()?;
    let date = chrono::DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|t| match configured_tz() {
            Some(tz) => t.with_timezone(&tz).format("%Y-%m-%d").to_string(),
            None => t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string(),
        })
        .or_else(|| ts.get(0..10).map(String::from))?;
    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
    Some(Record {
        message_id: msg.get("id").and_then(Value::as_str).map(String::from),
        model,
        date,
        usage: Usage {
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_write: n("cache_creation_input_tokens"),
            cache_read: n("cache_read_input_tokens"),
        },
    })
}

#[derive(Debug, Default)]
pub struct Summary {
    pub by_day: BTreeMap<String, Usage>,
    pub by_model: BTreeMap<String, Usage>,
    pub by_project: BTreeMap<String, Usage>,
}

pub fn project_from_text(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let v: Value = serde_json::from_str(line).ok()?;
        v.get("cwd")?.as_str().filter(|c| !c.is_empty()).map(String::from)
    })
}

pub fn summarize_files(files: &[PathBuf]) -> Summary {
    let mut s = Summary::default();
    let mut seen: HashSet<String> = HashSet::new();
    for path in files {
        let fallback = path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(text) = fs::read_to_string(path) else { continue };
        let project = project_from_text(&text).unwrap_or(fallback);
        for line in text.lines() {
            let Some(rec) = parse_line(line) else { continue };
            if let Some(id) = &rec.message_id {
                if !seen.insert(id.clone()) {
                    continue;
                }
            }
            s.by_day.entry(rec.date.clone()).or_default().add(&rec.usage);
            s.by_model.entry(rec.model.clone()).or_default().add(&rec.usage);
            s.by_project.entry(project.clone()).or_default().add(&rec.usage);
        }
    }
    s
}

const MAX_WALK_DEPTH: usize = 16;

pub fn find_jsonl(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_WALK_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let p = e.path();
            if ft.is_dir() {
                stack.push((p, depth + 1));
            } else if ft.is_file() && p.extension().is_some_and(|x| x == "jsonl") {
                out.push(p);
            }
        }
    }
    out
}

pub fn default_projects_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("projects"))
}

pub fn to_json(s: &Summary) -> String {
    let u = |x: &Usage| {
        serde_json::json!({
            "input": x.input, "output": x.output,
            "cache_write": x.cache_write, "cache_read": x.cache_read,
            "total": x.total(),
        })
    };
    let models: Vec<Value> = s
        .by_model
        .iter()
        .map(|(name, x)| {
            serde_json::json!({
                "model": name, "usage": u(x),
                "cost_usd": cost_usd(name, x),
            })
        })
        .collect();
    let days: Vec<Value> = s.by_day.iter().map(|(d, x)| serde_json::json!({"date": d, "tokens": x.total()})).collect();
    let projects: Vec<Value> = s.by_project.iter().map(|(p, x)| serde_json::json!({"project": p, "tokens": x.total()})).collect();
    let mut all = Usage::default();
    for x in s.by_day.values() {
        all.add(x);
    }
    serde_json::json!({
        "total": u(&all),
        "days": days,
        "models": models,
        "projects": projects,
    })
    .to_string()
}

pub fn is_internal_model(model: &str) -> bool {
    model.is_empty() || model.starts_with('<')
}

fn family_of(lower: &str) -> Option<&'static str> {
    [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")]
        .into_iter()
        .find(|(key, _)| lower.contains(key))
        .map(|(_, label)| label)
}

pub fn family_label(model: &str) -> String {
    family_of(&model.to_lowercase()).map(String::from).unwrap_or_else(|| model.to_string())
}

pub fn version_label(model: &str) -> String {
    let base = model.split('[').next().unwrap_or(model).to_lowercase();
    let Some(family) = family_of(&base) else { return model.to_string() };
    let numbers: Vec<&str> = base
        .split('-')
        .filter(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if numbers.is_empty() {
        family.to_string()
    } else {
        format!("{} {}", family, numbers.join("."))
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn version_label_drops_date_suffix() {
        assert_eq!(version_label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(version_label("claude-haiku-4-5"), "Haiku 4.5");
    }

    #[test]
    fn version_label_handles_both_naming_orders() {
        assert_eq!(version_label("claude-sonnet-5"), "Sonnet 5");
        assert_eq!(version_label("claude-sonnet-5-5"), "Sonnet 5.5");
        assert_eq!(version_label("claude-3-5-sonnet-20241022"), "Sonnet 3.5");
        assert_eq!(version_label("claude-opus-4-20250514"), "Opus 4");
        assert_eq!(version_label("claude-sonnet-4-5[1m]"), "Sonnet 4.5");
    }

    #[test]
    fn family_label_ignores_version_and_keeps_unknown_names() {
        assert_eq!(family_label("claude-sonnet-5-5"), "Sonnet");
        assert_eq!(family_label("claude-3-5-haiku-20241022"), "Haiku");
        assert_eq!(family_label("otro-modelo"), "otro-modelo");
    }

    #[test]
    fn internal_markers_are_not_models() {
        assert!(is_internal_model("<synthetic>"));
        assert!(is_internal_model(""));
        assert!(!is_internal_model("claude-sonnet-5"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE_A: &str = r#"{"type":"assistant","timestamp":"2026-11-14T12:00:00Z","message":{"id":"msg_1","model":"claude-sonnet-5-5","usage":{"input_tokens":100,"output_tokens":50,"cache_creation_input_tokens":1000,"cache_read_input_tokens":5000}}}"#;

    #[test]
    fn parses_usage_line() {
        let r = parse_line(LINE_A).expect("debe parsear");
        assert_eq!(r.model, "claude-sonnet-5-5");
        assert_eq!(r.date, "2026-11-14");
        assert_eq!(r.usage.total(), 6150);
    }

    #[test]
    fn ignores_user_lines() {
        let l = r#"{"type":"user","timestamp":"2026-11-14T10:00:00Z","message":{"role":"user","content":"hola"}}"#;
        assert!(parse_line(l).is_none());
    }

    #[test]
    fn cost_for_sonnet_matches_price_table() {
        let r = parse_line(LINE_A).unwrap();
        let c = cost_usd(&r.model, &r.usage).unwrap();
        assert!((c - 0.0042).abs() < 1e-9);
    }

    #[test]
    fn cost_for_haiku_4_5_matches_price_table() {
        let u = Usage { input: 1_000_000, output: 1_000_000, cache_write: 1_000_000, cache_read: 1_000_000 };
        let c = cost_usd("claude-haiku-4-5-20251001", &u).unwrap();
        assert!((c - 7.35).abs() < 1e-9);
    }

    #[test]
    fn cost_for_opus_and_sonnet_4_matches_price_table() {
        let u = Usage { input: 1_000_000, output: 1_000_000, cache_write: 1_000_000, cache_read: 1_000_000 };
        assert!((cost_usd("claude-sonnet-4-5-20250929", &u).unwrap() - 22.05).abs() < 1e-9);
        assert!((cost_usd("claude-opus-4-5-20251101", &u).unwrap() - 36.75).abs() < 1e-9);
        assert!((cost_usd("claude-opus-4-20250514", &u).unwrap() - 110.25).abs() < 1e-9);
    }

    #[test]
    fn unknown_model_has_no_cost() {
        let u = Usage { input: 10, ..Default::default() };
        assert!(cost_usd("claude-opus-5-5", &u).is_none());
    }

    #[test]
    fn project_comes_from_cwd() {
        let text = r#"{"type":"user","cwd":"C:\\Users\\dev\\projects\\demo-app"}"#;
        assert_eq!(project_from_text(text).unwrap(), r"C:\Users\dev\projects\demo-app");
    }

    #[test]
    fn dedupes_same_message_id() {
        let dir = std::env::temp_dir().join("claudly-core-test-dedupe");
        let _ = fs::remove_dir_all(&dir);
        let proj = dir.join("-proyecto");
        fs::create_dir_all(&proj).unwrap();
        let f = proj.join("s.jsonl");
        fs::write(&f, format!("{LINE_A}\n{LINE_A}\n")).unwrap();
        let s = summarize_files(&[f]);
        assert_eq!(s.by_model["claude-sonnet-5-5"].total(), 6150);
        assert_eq!(s.by_project["-proyecto"].total(), 6150);
        let _ = fs::remove_dir_all(&dir);
    }
}
