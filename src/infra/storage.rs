#[cfg(target_os = "windows")]
use base64::engine::general_purpose::STANDARD;
#[cfg(target_os = "windows")]
use base64::Engine as _;
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const DPAPI_PREFIX: &str = "DPAPI:";
const KEYRING_PREFIX: &str = "KEYRING:";
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(any(target_os = "windows", test))]
pub fn zero_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe {
            std::ptr::write_volatile(b, 0);
        }
    }
    std::sync::atomic::compiler_fence(Ordering::SeqCst);
}

fn temp_path(path: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{pid}.{seq}.tmp"));
    PathBuf::from(name)
}

fn rename_replace(tmp: &Path, dst: &Path) -> Result<()> {
    let mut last_err = None;
    for attempt in 0..3 {
        match fs::rename(tmp, dst) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == ErrorKind::PermissionDenied && attempt < 2 => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(e) => {
                let _ = fs::remove_file(tmp);
                return Err(e);
            }
        }
    }
    let _ = fs::remove_file(tmp);
    Err(last_err.unwrap_or_else(|| Error::other("rename failed")))
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    let res = (|| -> Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    rename_replace(&tmp, path)
}

pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    let write_res = (|| -> Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            opts.mode(0o600);
            let mut f = opts.open(&tmp)?;
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
            f.write_all(bytes)?;
            f.sync_all()?;
            return Ok(());
        }
        #[allow(unreachable_code)]
        {
            let mut f = opts.open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            Ok(())
        }
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    rename_replace(&tmp, path)
}

#[cfg(target_os = "windows")]
mod dpapi {
    use super::zero_bytes;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let mut in_buf = plain.to_vec();
        let in_blob = DataBlob {
            cb_data: u32::try_from(in_buf.len()).ok()?,
            pb_data: in_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        zero_bytes(&mut in_buf);
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let res = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Some(res)
    }

    pub fn unprotect(cipher: &[u8]) -> Option<Vec<u8>> {
        let mut in_buf = cipher.to_vec();
        let in_blob = DataBlob {
            cb_data: u32::try_from(in_buf.len()).ok()?,
            pb_data: in_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts_mut(out_blob.pb_data, out_blob.cb_data as usize) };
        let res = slice.to_vec();
        zero_bytes(slice);
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Some(res)
    }
}

#[cfg(target_os = "linux")]
mod linux_keyring {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    pub fn account_key(path: &Path) -> String {
        path.file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("secret")
            .to_string()
    }

    pub fn store(key: &str, plaintext: &[u8]) -> bool {
        let Ok(mut child) = Command::new("secret-tool")
            .args(["store", "--label=Claudly", "service", "claudly", "account", key])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        if let Some(mut stdin) = child.stdin.take() {
            if stdin.write_all(plaintext).is_err() {
                return false;
            }
        }
        child.wait().map(|s| s.success()).unwrap_or(false)
    }

    pub fn lookup(key: &str) -> Option<String> {
        let out = Command::new("secret-tool")
            .args(["lookup", "service", "claudly", "account", key])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok().filter(|s| !s.is_empty())
    }

    pub fn clear(key: &str) {
        let _ = Command::new("secret-tool")
            .args(["clear", "service", "claudly", "account", key])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub fn write_private_secret(path: &Path, plaintext: &[u8]) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let cipher = dpapi::protect(plaintext)
            .ok_or_else(|| Error::other("dpapi encrypt failed"))?;
        let encoded = format!("{DPAPI_PREFIX}{}", STANDARD.encode(cipher));
        write_private(path, encoded.as_bytes())
    }
    #[cfg(target_os = "linux")]
    {
        let key = linux_keyring::account_key(path);
        if linux_keyring::store(&key, plaintext) {
            let marker = format!("{KEYRING_PREFIX}{key}");
            return write_private(path, marker.as_bytes());
        }
        write_private(path, plaintext)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        write_private(path, plaintext)
    }
}

pub fn read_private_secret(path: &Path) -> Result<String> {
    let raw = fs::read_to_string(path)?;
    if let Some(encoded) = raw.strip_prefix(DPAPI_PREFIX) {
        #[cfg(target_os = "windows")]
        {
            let cipher = STANDARD
                .decode(encoded.trim())
                .map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
            let plain = dpapi::unprotect(&cipher)
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "dpapi decrypt failed"))?;
            return String::from_utf8(plain).map_err(|e| Error::new(ErrorKind::InvalidData, e));
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = encoded;
            return Err(Error::new(ErrorKind::InvalidData, "dpapi unsupported"));
        }
    }
    if let Some(key) = raw.strip_prefix(KEYRING_PREFIX) {
        #[cfg(target_os = "linux")]
        {
            return linux_keyring::lookup(key.trim())
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "keyring lookup failed"));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = key;
            return Err(Error::new(ErrorKind::InvalidData, "keyring unsupported"));
        }
    }
    Ok(raw)
}

pub fn remove_private_secret(path: &Path) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Some(key) = raw.strip_prefix(KEYRING_PREFIX) {
                linux_keyring::clear(key.trim());
            }
        }
    }
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn secret_storage_roundtrips_and_protects_on_windows() {
        let root = TempDir::new().unwrap();
        let path = root.path().join("secret.json");
        let payload = r#"{"access_token":"secret-value"}"#;
        write_private_secret(&path, payload.as_bytes()).unwrap();
        let raw_on_disk = fs::read_to_string(&path).unwrap();
        #[cfg(target_os = "windows")]
        {
            assert!(raw_on_disk.starts_with(DPAPI_PREFIX));
            assert!(!raw_on_disk.contains("secret-value"));
        }
        assert_eq!(read_private_secret(&path).unwrap(), payload);
        remove_private_secret(&path);
        assert!(!path.exists());
    }

    #[test]
    fn write_atomic_replaces_existing_file_without_leaving_temp() {
        let root = TempDir::new().unwrap();
        let path = root.path().join("data.json");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let count = fs::read_dir(root.path()).unwrap().count();
        assert_eq!(count, 1);
    }

    #[test]
    fn zero_bytes_clears_buffer() {
        let mut buf = b"top-secret".to_vec();
        zero_bytes(&mut buf);
        assert!(buf.iter().all(|&b| b == 0));
    }
}
