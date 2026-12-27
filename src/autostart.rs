use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

use crate::winutil::{wide, win32_error};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Herobora";

/// Команда, которая записывается в автозагрузку текущего пользователя.
pub fn autostart_command() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Не удалось определить путь к Herobora.exe: {error}"))?;
    Ok(format!("\"{}\"", exe.display()))
}

/// Добавляет или удаляет запись Herobora в HKCU\...\Run.
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let subkey = wide(RUN_KEY);
    let value_name = wide(RUN_VALUE);

    unsafe {
        let mut key: HKEY = null_mut();
        let mut disposition = 0u32;
        let result = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut key,
            &mut disposition,
        );
        if result != ERROR_SUCCESS {
            return Err(win32_error("открыть раздел автозагрузки", result));
        }

        let outcome = if enabled {
            match autostart_command() {
                Ok(command) => {
                    let data = wide(&command);
                    let bytes = (data.len() * std::mem::size_of::<u16>()) as u32;
                    let code = RegSetValueExW(
                        key,
                        value_name.as_ptr(),
                        0,
                        REG_SZ,
                        data.as_ptr() as *const u8,
                        bytes,
                    );
                    if code == ERROR_SUCCESS {
                        Ok(())
                    } else {
                        Err(win32_error("включить автозапуск", code))
                    }
                }
                Err(error) => Err(error),
            }
        } else {
            let code = RegDeleteValueW(key, value_name.as_ptr());
            if code == ERROR_SUCCESS || code == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(win32_error("отключить автозапуск", code))
            }
        };

        RegCloseKey(key);
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_a_quoted_executable_path() {
        let command = autostart_command().unwrap();
        assert!(command.starts_with('"'));
        assert!(command.ends_with('"'));
        assert!(command.to_lowercase().contains("herobora"));
    }
}
