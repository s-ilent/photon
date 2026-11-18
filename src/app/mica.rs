use super::PhotonApp;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;

// DWM enum values from dwmapi.h. SYSTEMBACKDROP_TYPE requires Windows 11
// 22H2 (build 22621); older systems reject it and keep the solid fallback.
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_MAINWINDOW: u32 = 2;

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut c_void,
        attribute: u32,
        value: *const c_void,
        value_size: u32,
    ) -> i32;
}

impl PhotonApp {
    /// Apply the DWM backdrop to eframe's main HWND and match Photon's appearance.
    pub(crate) fn apply_mica_backdrop(&mut self, frame: &eframe::Frame, dark: bool) {
        let needs_backdrop = self.mica_backdrop.is_none();
        let needs_theme = self.mica_backdrop == Some(true) && self.mica_dark_mode != Some(dark);
        if !needs_backdrop && !needs_theme {
            return;
        }

        let Ok(window_handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(window_handle) = window_handle.as_raw() else {
            return;
        };
        let hwnd = window_handle.hwnd.get() as *mut c_void;

        if needs_backdrop {
            let backdrop_type = DWMSBT_MAINWINDOW;
            // SAFETY: This public DWM attribute takes a pointer to a DWORD enum value.
            let result = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&backdrop_type as *const u32).cast(),
                    std::mem::size_of_val(&backdrop_type) as u32,
                )
            };
            let applied = result >= 0;
            if !applied {
                log::debug!(
                    "DWM Mica backdrop unavailable (HRESULT 0x{:08X})",
                    result as u32
                );
            }
            self.mica_backdrop = Some(applied);
            if !applied {
                return;
            }
        }

        if self.mica_backdrop == Some(true) && self.mica_dark_mode != Some(dark) {
            let dark_mode: i32 = if dark { 1 } else { 0 };
            // SAFETY: This DWM attribute takes a pointer to a Win32 BOOL.
            let result = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark_mode as *const i32).cast(),
                    std::mem::size_of_val(&dark_mode) as u32,
                )
            };
            if result < 0 {
                log::debug!(
                    "DWM appearance update unavailable (HRESULT 0x{:08X})",
                    result as u32
                );
            }
            self.mica_dark_mode = Some(dark);
        }
    }
}
