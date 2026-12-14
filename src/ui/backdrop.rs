#[cfg(target_os = "windows")]
mod win {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::{c_char, c_void};

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;

    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }

    type SetWcaFn = unsafe extern "system" fn(*mut c_void, *mut WindowCompositionAttribData) -> i32;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *const c_void;
    }

    fn set_wca(hwnd: *mut c_void, enable: bool) {
        unsafe {
            let module = GetModuleHandleA(c"user32.dll".as_ptr());
            if module.is_null() {
                return;
            }
            let proc = GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr());
            if proc.is_null() {
                return;
            }
            let func: SetWcaFn = std::mem::transmute(proc);
            let mut policy = AccentPolicy {
                accent_state: if enable { ACCENT_ENABLE_ACRYLICBLURBEHIND } else { ACCENT_DISABLED },
                accent_flags: 0,
                gradient_color: if enable { 0x33_1E_16_12 } else { 0 },
                animation_id: 0,
            };
            let mut data = WindowCompositionAttribData {
                attrib: WCA_ACCENT_POLICY,
                pv_data: &mut policy as *mut AccentPolicy as *mut c_void,
                cb_data: std::mem::size_of::<AccentPolicy>(),
            };
            let _ = func(hwnd, &mut data);
        }
    }

    fn hwnd_from(frame: &eframe::Frame) -> Option<*mut c_void> {
        let handle = frame.window_handle().ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut c_void),
            _ => None,
        }
    }

    pub fn set_glass(frame: &eframe::Frame, enable: bool) {
        let Some(hwnd) = hwnd_from(frame) else {
            return;
        };
        unsafe {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let corner: i32 = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
        set_wca(hwnd, enable);
    }
}

pub(crate) fn set_glass(frame: &eframe::Frame, enable: bool) {
    #[cfg(target_os = "windows")]
    win::set_glass(frame, enable);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (frame, enable);
    }
}
