use crate::infra::config::Config;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 512 * 1024;
static LOCK: Mutex<()> = Mutex::new(());

pub fn log_path() -> Option<PathBuf> {
    Some(Config::path()?.parent()?.join("claudly.log"))
}

pub fn warn(msg: &str) {
    if let Some(path) = log_path() {
        write_line(&path, "WARN", msg, MAX_LOG_BYTES);
    }
}

pub fn error(msg: &str) {
    if let Some(path) = log_path() {
        write_line(&path, "ERROR", msg, MAX_LOG_BYTES);
    }
}

fn rotated_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

fn write_line(path: &Path, level: &str, msg: &str, max_bytes: u64) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let backup = rotated_path(path);
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, &backup);
        }
    }
    let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let clean: String = msg
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .take(512)
        .collect();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{ts}] {level} {clean}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn writes_and_rotates_when_limit_exceeded() {
        let root = TempDir::new().unwrap();
        let path = root.path().join("claudly.log");
        write_line(&path, "WARN", "first\nline", 20);
        let first = fs::read_to_string(&path).unwrap();
        assert!(first.contains("WARN first line"));
        assert!(!first.trim_end().contains('\n'));

        write_line(&path, "ERROR", "second entry", 20);
        let backup = rotated_path(&path);
        assert!(backup.exists());
        assert!(fs::read_to_string(&backup).unwrap().contains("first line"));
        assert!(fs::read_to_string(&path).unwrap().contains("ERROR second entry"));
    }
}
