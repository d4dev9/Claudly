use crate::infra::config::Config;
use crate::infra::storage::write_atomic;
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MARKER: &str = "--statusline";
const UNAVAILABLE_AFTER_SECS: i64 = 120;
pub const STALE_AFTER_SECS: i64 = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub used_pct: f64,
    pub resets_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanData {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Connection {
    Connected,
    Pending,
    Unavailable,
    Disconnected,
}

pub fn is_stale(p: &PlanData, now: i64) -> bool {
    now - p.updated_at > STALE_AFTER_SECS
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn app_dir() -> Option<PathBuf> {
    Config::path()?.parent().map(PathBuf::from)
}

fn plan_path() -> Option<PathBuf> {
    Some(app_dir()?.join("plan.json"))
}

fn chain_path() -> Option<PathBuf> {
    Some(app_dir()?.join("statusline-chain.json"))
}

fn backup_path() -> Option<PathBuf> {
    Some(app_dir()?.join("settings.backup.json"))
}

pub fn claude_settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("settings.json"))
}

fn window_from(v: &Value) -> Option<Window> {
    Some(Window { used_pct: v.get("used_percentage")?.as_f64()?, resets_at: v.get("resets_at").and_then(Value::as_i64) })
}

pub fn parse_payload(v: &Value, now: i64) -> Option<PlanData> {
    let rl = v.get("rate_limits")?;
    let five_hour = rl.get("five_hour").and_then(window_from);
    let seven_day = rl.get("seven_day").and_then(window_from);
    if five_hour.is_none() && seven_day.is_none() {
        return None;
    }
    Some(PlanData { five_hour, seven_day, updated_at: now })
}

fn window_json(w: &Option<Window>) -> Value {
    match w {
        Some(w) => json!({ "used_percentage": w.used_pct, "resets_at": w.resets_at }),
        None => Value::Null,
    }
}

pub fn plan_to_json(p: &PlanData) -> String {
    serde_json::to_string_pretty(&json!({
        "five_hour": window_json(&p.five_hour),
        "seven_day": window_json(&p.seven_day),
        "updated_at": p.updated_at,
    }))
    .unwrap_or_default()
}

pub fn plan_from_json(text: &str) -> Option<PlanData> {
    let v: Value = serde_json::from_str(text).ok()?;
    let five_hour = v.get("five_hour").and_then(window_from);
    let seven_day = v.get("seven_day").and_then(window_from);
    Some(PlanData { five_hour, seven_day, updated_at: v.get("updated_at")?.as_i64()? })
}

pub fn load_plan() -> Option<PlanData> {
    plan_from_json(&std::fs::read_to_string(plan_path()?).ok()?)
}

fn save_plan(p: &PlanData) -> std::io::Result<()> {
    let path = plan_path().ok_or_else(|| std::io::Error::other("sin carpeta de configuración"))?;
    write_atomic(&path, plan_to_json(p).as_bytes())
}

pub fn run_statusline() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if let Ok(v) = serde_json::from_str::<Value>(&input) {
        if let Some(p) = parse_payload(&v, now()) {
            let _ = save_plan(&p);
        }
    }
    if let Some(cmd) = chained_command() {
        run_chained(&cmd, &input);
    }
}

fn chained_command() -> Option<String> {
    let chain: Value = serde_json::from_str(&std::fs::read_to_string(chain_path()?).ok()?).ok()?;
    chain.get("previous")?.get("command")?.as_str().map(String::from).filter(|c| !c.trim().is_empty())
}

#[cfg(windows)]
fn git_bash() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| PathBuf::from(dir).join("Git").join("bin").join("bash.exe"))
        .find(|p| p.exists())
}

fn run_chained(cmd: &str, input: &str) {
    use std::process::{Command, Stdio};
    let mut attempts: Vec<Command> = Vec::new();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(bash) = git_bash() {
            let mut c = Command::new(bash);
            c.arg("-c").arg(cmd);
            attempts.push(c);
        }
        let mut c = Command::new("cmd");
        c.arg("/C").raw_arg(cmd);
        attempts.push(c);
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        attempts.push(c);
    }
    for mut c in attempts {
        c.stdin(Stdio::piped()).stdout(Stdio::inherit()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        if let Ok(mut child) = c.spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(input.as_bytes());
            }
            let _ = child.wait();
            return;
        }
    }
}

fn read_settings() -> Result<(Map<String, Value>, bool), String> {
    let path = claude_settings_path().ok_or("no encuentro tu carpeta de usuario")?;
    if !path.exists() {
        return Ok((Map::new(), false));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if text.trim().is_empty() {
        return Ok((Map::new(), true));
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => Ok((m, true)),
        _ => Err(format!("invalid:{}", path.display())),
    }
}

fn write_settings(m: Map<String, Value>) -> Result<(), String> {
    let path = claude_settings_path().ok_or("no encuentro tu carpeta de usuario")?;
    let text = serde_json::to_string_pretty(&Value::Object(m)).map_err(|e| e.to_string())?;
    write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
}

fn our_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let p = exe.display().to_string().replace('\\', "/");
    Ok(format!("\"{p}\" {MARKER}"))
}

fn is_ours(status_line: &Value) -> bool {
    status_line.get("command").and_then(Value::as_str).map(|c| c.contains(MARKER) && c.to_lowercase().contains("claudly")).unwrap_or(false)
}

fn read_chain() -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(chain_path()?).ok()?).ok()
}

pub fn is_connected() -> Result<bool, String> {
    let (m, _) = read_settings()?;
    Ok(m.get("statusLine").map(is_ours).unwrap_or(false))
}

pub fn connect() -> Result<(), String> {
    let (mut m, existed) = read_settings()?;
    if m.get("statusLine").map(is_ours).unwrap_or(false) {
        return Ok(());
    }
    let dir = app_dir().ok_or("sin carpeta de configuración")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let backup = backup_path().ok_or("sin carpeta de configuración")?;
    if existed {
        let src = claude_settings_path().ok_or("no encuentro tu carpeta de usuario")?;
        std::fs::copy(src, &backup).map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&backup);
    }
    let previous = m.get("statusLine").cloned();
    let chain = json!({ "settings_existed": existed, "previous": previous, "connected_at": now() });
    let chain_file = chain_path().ok_or("sin carpeta de configuración")?;
    write_atomic(&chain_file, serde_json::to_string_pretty(&chain).unwrap_or_default().as_bytes())
        .map_err(|e| e.to_string())?;

    let mut sl = Map::new();
    sl.insert("type".into(), json!("command"));
    sl.insert("command".into(), json!(our_command()?));
    if let Some(pad) = previous.as_ref().and_then(|p| p.get("padding")) {
        sl.insert("padding".into(), pad.clone());
    }
    m.insert("statusLine".into(), Value::Object(sl));
    write_settings(m)
}

pub fn disconnect() -> Result<(), String> {
    let chain = read_chain().ok_or("no encuentro el respaldo de la conexión")?;
    let (mut m, _) = read_settings()?;
    if !m.get("statusLine").map(is_ours).unwrap_or(false) {
        return Ok(());
    }
    match chain.get("previous") {
        Some(prev) if !prev.is_null() => {
            m.insert("statusLine".into(), prev.clone());
        }
        _ => {
            m.remove("statusLine");
        }
    }
    let existed = chain.get("settings_existed").and_then(Value::as_bool).unwrap_or(true);
    if !existed && m.is_empty() {
        if let Some(p) = claude_settings_path() {
            let _ = std::fs::remove_file(p);
        }
    } else {
        write_settings(m)?;
    }
    if let Some(p) = chain_path() {
        let _ = std::fs::remove_file(p);
    }
    Ok(())
}

pub fn connection(plan: &Option<PlanData>) -> Result<Connection, String> {
    if !is_connected()? {
        return Ok(Connection::Disconnected);
    }
    let connected_at = read_chain().and_then(|c| c.get("connected_at").and_then(Value::as_i64)).unwrap_or(0);
    if plan.as_ref().map(|p| p.updated_at >= connected_at).unwrap_or(false) {
        return Ok(Connection::Connected);
    }
    if newest_log_secs().map(|t| t > connected_at + UNAVAILABLE_AFTER_SECS).unwrap_or(false) {
        Ok(Connection::Unavailable)
    } else {
        Ok(Connection::Pending)
    }
}

fn newest_log_secs() -> Option<i64> {
    let dir = claudly_core::default_projects_dir()?;
    claudly_core::find_jsonl(&dir)
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_without_rate_limits_gives_nothing() {
        assert!(parse_payload(&json!({ "model": {} }), 1).is_none());
        assert!(parse_payload(&json!({ "rate_limits": {} }), 1).is_none());
        assert!(parse_payload(&json!({ "rate_limits": null }), 1).is_none());
    }

    #[test]
    fn payload_with_rate_limits_roundtrips() {
        let v = json!({ "rate_limits": { "five_hour": { "used_percentage": 34.0, "resets_at": 100 }, "seven_day": { "used_percentage": 12 } } });
        let p = parse_payload(&v, 5).unwrap();
        assert_eq!(p.five_hour.unwrap().used_pct, 34.0);
        assert_eq!(p.seven_day.unwrap().resets_at, None);
        assert_eq!(plan_from_json(&plan_to_json(&p)).unwrap(), p);
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn sandbox(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("claudly-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home/.claude")).unwrap();
        std::fs::create_dir_all(base.join("cfg")).unwrap();
        std::env::remove_var("APPDATA");
        std::env::remove_var("USERPROFILE");
        std::env::set_var("HOME", base.join("home"));
        std::env::set_var("XDG_CONFIG_HOME", base.join("cfg"));
        base
    }

    fn settings(base: &std::path::Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(base.join("home/.claude/settings.json")).unwrap()).unwrap()
    }

    fn write_settings(base: &std::path::Path, text: &str) {
        std::fs::write(base.join("home/.claude/settings.json"), text).unwrap();
    }

    fn plan_at(updated_at: i64) -> PlanData {
        PlanData {
            five_hour: Some(Window { used_pct: 34.0, resets_at: Some(1) }),
            seven_day: Some(Window { used_pct: 12.0, resets_at: Some(2) }),
            updated_at,
        }
    }

    #[test]
    fn connect_keeps_other_keys_and_disconnect_restores_original() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("chain");
        write_settings(&base, r#"{"theme":"dark","statusLine":{"type":"command","command":"echo ORIGINAL","padding":2}}"#);

        connect().unwrap();
        let v = settings(&base);
        assert_eq!(v["theme"], "dark");
        assert!(is_ours(&v["statusLine"]));
        assert_eq!(v["statusLine"]["padding"], 2);
        assert!(chained_command().is_some() || read_chain().is_some());
        assert_eq!(chained_command().as_deref(), Some("echo ORIGINAL"));

        disconnect().unwrap();
        let v = settings(&base);
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["statusLine"]["command"], "echo ORIGINAL");
    }

    #[test]
    fn connect_without_previous_status_line_removes_it_on_disconnect() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("nochain");
        write_settings(&base, "{}");
        connect().unwrap();
        assert!(is_connected().unwrap());
        disconnect().unwrap();
        assert!(settings(&base).get("statusLine").is_none());
        assert!(!is_connected().unwrap());
    }

    #[test]
    fn connect_twice_does_not_chain_itself() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("twice");
        write_settings(&base, "{}");
        connect().unwrap();
        let first = std::fs::read_to_string(base.join("home/.claude/settings.json")).unwrap();
        connect().unwrap();
        assert_eq!(first, std::fs::read_to_string(base.join("home/.claude/settings.json")).unwrap());
        assert!(chained_command().is_none());
    }

    #[test]
    fn invalid_settings_are_never_touched() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("invalid");
        let broken = "{ esto no es json";
        write_settings(&base, broken);
        assert!(connect().unwrap_err().starts_with("invalid:"));
        assert!(disconnect().is_err());
        assert_eq!(std::fs::read_to_string(base.join("home/.claude/settings.json")).unwrap(), broken);
    }

    #[test]
    fn connection_states_follow_data_and_activity() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("states");
        write_settings(&base, "{}");
        assert_eq!(connection(&None).unwrap(), Connection::Disconnected);

        connect().unwrap();
        let connected_at = read_chain().unwrap()["connected_at"].as_i64().unwrap();
        assert_eq!(connection(&None).unwrap(), Connection::Pending);
        assert_eq!(connection(&Some(plan_at(connected_at - 5))).unwrap(), Connection::Pending);
        assert_eq!(connection(&Some(plan_at(connected_at + 5))).unwrap(), Connection::Connected);
        let projects = base.join("home/.claude/projects/p");
        std::fs::create_dir_all(&projects).unwrap();
        let log = projects.join("s.jsonl");
        std::fs::write(&log, "{}\n").unwrap();
        let later = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs((connected_at + 3600) as u64);
        std::fs::File::options().write(true).open(&log).unwrap().set_modified(later).unwrap();
        assert_eq!(connection(&None).unwrap(), Connection::Unavailable);
    }

    #[test]
    fn staleness_after_ten_minutes() {
        let p = plan_at(1000);
        assert!(!is_stale(&p, 1000 + STALE_AFTER_SECS));
        assert!(is_stale(&p, 1000 + STALE_AFTER_SECS + 1));
    }

    #[test]
    fn statusline_payload_is_saved_only_with_limits() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("payload");
        assert!(parse_payload(&json!({ "model": {} }), 1).is_none());
        let p = parse_payload(&json!({ "rate_limits": { "five_hour": { "used_percentage": 5, "resets_at": 9 } } }), 77).unwrap();
        save_plan(&p).unwrap();
        assert_eq!(load_plan().unwrap().updated_at, 77);
        assert!(base.join("cfg/Claudly/plan.json").exists());
    }

    #[test]
    fn command_is_quoted_with_forward_slashes() {
        let cmd = format!("\"{}\" {MARKER}", PathBuf::from("C:\\Apps\\claudly.exe").display().to_string().replace('\\', "/"));
        assert_eq!(cmd, "\"C:/Apps/claudly.exe\" --statusline");
        assert!(is_ours(&json!({ "command": cmd })));
    }
}

