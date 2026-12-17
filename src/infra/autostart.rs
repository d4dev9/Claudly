use std::path::Path;

pub fn is_supported() -> bool {
    cfg!(any(target_os = "windows", target_os = "linux"))
}

pub fn format_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(any(target_os = "linux", test))]
pub fn desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Claudly\nComment=Claude usage monitor\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        format_command(exe)
    )
}

#[cfg(target_os = "windows")]
mod win {
    use super::format_command;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type Hkey = *mut std::ffi::c_void;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
    const KEY_READ: u32 = 0x20019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "Claudly";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            h_key: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(h_key: Hkey, lp_value_name: *const u16) -> i32;
        fn RegCloseKey(h_key: Hkey) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn is_enabled() -> bool {
        let subkey = wide(RUN_SUBKEY);
        let name = wide(VALUE_NAME);
        let mut hkey: Hkey = ptr::null_mut();
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status != ERROR_SUCCESS || hkey.is_null() {
            return false;
        }
        let mut val_type: u32 = 0;
        let mut data_len: u32 = 0;
        let q = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                ptr::null_mut(),
                &mut val_type,
                ptr::null_mut(),
                &mut data_len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        q == ERROR_SUCCESS && val_type == REG_SZ && data_len > 2
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = wide(RUN_SUBKEY);
        let name = wide(VALUE_NAME);
        let mut hkey: Hkey = ptr::null_mut();
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
        if status != ERROR_SUCCESS || hkey.is_null() {
            return Err(format!("RegOpenKeyExW failed ({status})"));
        }
        let res = if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = wide(&format_command(&exe));
            let bytes = (cmd.len() * 2) as u32;
            let s = unsafe {
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd.as_ptr() as *const u8,
                    bytes,
                )
            };
            if s == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed ({s})"))
            }
        } else {
            let s = unsafe { RegDeleteValueW(hkey, name.as_ptr()) };
            if s == ERROR_SUCCESS || s == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed ({s})"))
            }
        };
        unsafe {
            RegCloseKey(hkey);
        }
        res
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::desktop_entry;
    use crate::infra::storage::write_atomic;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    fn entry_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart").join("claudly.desktop"))
    }

    pub fn is_enabled() -> bool {
        entry_path().is_some_and(|p| p.exists())
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let path = entry_path().ok_or_else(|| "missing XDG config directory".to_string())?;
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            write_atomic(&path, desktop_entry(&exe).as_bytes()).map_err(|e| e.to_string())
        } else {
            match std::fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
    }
}

pub fn is_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        win::is_enabled()
    }
    #[cfg(target_os = "linux")]
    {
        linux::is_enabled()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}

pub fn set_enabled(enable: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::set_enabled(enable)
    }
    #[cfg(target_os = "linux")]
    {
        linux::set_enabled(enable)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = enable;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn quotes_executable_path_for_registry() {
        let p = PathBuf::from(r"C:\Program Files\Claudly\claudly.exe");
        assert_eq!(format_command(&p), r#""C:\Program Files\Claudly\claudly.exe""#);
    }

    #[test]
    fn formats_linux_desktop_entry() {
        let p = PathBuf::from("/usr/local/bin/claudly");
        let entry = desktop_entry(&p);
        assert!(entry.contains("[Desktop Entry]"));
        assert!(entry.contains("Exec=\"/usr/local/bin/claudly\""));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
    }
}
