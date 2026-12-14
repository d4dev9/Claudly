use std::path::Path;
use std::time::{Duration, SystemTime};

pub fn active(projects: &Path, within: Duration) -> bool {
    let cutoff = match SystemTime::now().checked_sub(within) {
        Some(c) => c,
        None => return false,
    };
    walk(projects, cutoff, 0)
}

fn walk(dir: &Path, cutoff: SystemTime, depth: u8) -> bool {
    if depth > 4 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        if p.file_name().is_some_and(|n| n == "subagents") {
            if recent_logs(&p, cutoff) {
                return true;
            }
        } else if walk(&p, cutoff, depth + 1) {
            return true;
        }
    }
    false
}

fn recent_logs(dir: &Path, cutoff: SystemTime) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let p = e.path();
        p.extension().is_some_and(|x| x == "jsonl")
            && e.metadata().and_then(|m| m.modified()).map(|t| t > cutoff).unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claudly-agents-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("proj/sess/subagents")).unwrap();
        d
    }

    #[test]
    fn recent_subagent_log_is_active() {
        let d = tree("recent");
        fs::write(d.join("proj/sess/subagents/agent-1.jsonl"), "{}\n").unwrap();
        assert!(active(&d, Duration::from_secs(60)));
    }

    #[test]
    fn old_subagent_log_is_not_active() {
        let d = tree("old");
        let f = d.join("proj/sess/subagents/agent-1.jsonl");
        fs::write(&f, "{}\n").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&f).unwrap().set_modified(old).unwrap();
        assert!(!active(&d, Duration::from_secs(60)));
    }

    #[test]
    fn main_session_log_is_not_a_subagent() {
        let d = tree("main");
        fs::write(d.join("proj/sess.jsonl"), "{}\n").unwrap();
        assert!(!active(&d, Duration::from_secs(60)));
    }
}
