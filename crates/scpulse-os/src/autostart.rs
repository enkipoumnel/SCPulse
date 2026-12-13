use std::ptr::null_mut;
use tracing::{info, warn};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "SCPulse";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enables or disables automatic launch of SCPulse into minimized Game Mode (`tray`) on Windows login
/// via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (no admin privileges required).
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        let subkey = to_wide(RUN_SUBKEY);
        let mut hkey: HKEY = null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status != 0 {
            return Err(format!("RegOpenKeyExW failed with code {status}"));
        }

        let val_name = to_wide(VALUE_NAME);
        let res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Could not resolve current_exe: {e}"))?;
            let cmd_line = format!("\"{}\" tray", exe.display());
            let data = to_wide(&cmd_line);
            let byte_len = (data.len() * std::mem::size_of::<u16>()) as u32;
            let set_status = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr() as *const u8,
                byte_len,
            );
            if set_status == 0 {
                info!("Enabled Windows autostart (Game Mode tray): {cmd_line}");
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed with code {set_status}"))
            }
        } else {
            let del_status = RegDeleteValueW(hkey, val_name.as_ptr());
            if del_status == 0 || del_status == 2 {
                // 2 = ERROR_FILE_NOT_FOUND (already removed)
                info!("Disabled Windows autostart");
                Ok(())
            } else {
                warn!("RegDeleteValueW returned code {del_status}");
                Ok(())
            }
        };

        RegCloseKey(hkey);
        res
    }
}
