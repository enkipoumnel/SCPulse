#[cfg(windows)]
use std::ptr::null_mut;
use tracing::info;
#[cfg(windows)]
use tracing::warn;
#[cfg(windows)]
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

#[cfg(windows)]
use crate::to_wide;
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "SCPulse";

#[cfg(windows)]
/// Enables or disables automatic launch of SCPulse into minimized Game Mode (`tray`) on login.
#[cfg(windows)]
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    // Resolve executable path before opening the registry handle so early `?` never leaks `hkey`.
    let cmd_line = if enabled {
        let exe =
            std::env::current_exe().map_err(|e| format!("Could not resolve current_exe: {e}"))?;
        Some(format!("\"{}\" tray", exe.display()))
    } else {
        None
    };

    // SAFETY: All strings passed to Win32 Registry APIs are NUL-terminated UTF-16 buffers,
    // `hkey` is initialized by `RegOpenKeyExW` on success and unconditionally closed via `RegCloseKey`.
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
        let res = if let Some(cmd_line) = cmd_line {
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
            if del_status == 0 || del_status == ERROR_FILE_NOT_FOUND {
                info!("Disabled Windows autostart");
                Ok(())
            } else {
                warn!("RegDeleteValueW failed with code {del_status}");
                Err(format!("RegDeleteValueW failed with code {del_status}"))
            }
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(not(windows))]
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .ok_or_else(|| "Could not determine ~/.config directory".to_string())?;
    let autostart_dir = config_dir.join("autostart");
    let desktop_file = autostart_dir.join("scpulse.desktop");

    if enabled {
        std::fs::create_dir_all(&autostart_dir)
            .map_err(|e| format!("Could not create autostart dir: {e}"))?;
        let exe =
            std::env::current_exe().map_err(|e| format!("Could not resolve current_exe: {e}"))?;
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=SCPulse\nExec=\"{}\" gui\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&desktop_file, content)
            .map_err(|e| format!("Could not write desktop autostart entry: {e}"))?;
        info!("Enabled Linux autostart: {}", desktop_file.display());
    } else if desktop_file.exists() {
        std::fs::remove_file(&desktop_file)
            .map_err(|e| format!("Could not remove desktop autostart entry: {e}"))?;
        info!("Disabled Linux autostart");
    }
    Ok(())
}
