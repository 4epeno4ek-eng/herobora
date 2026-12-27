//! Работа с классическими Win32 Edit-контролами (например, «Блокнот»)
//! напрямую через сообщения окна — без буфера обмена и без имитации ввода.
//!
//! `EM_GETSEL`, `WM_GETTEXT`, `EM_REPLACESEL` и `WM_GETTEXTLENGTH` входят в
//! диапазон системных сообщений, которые USER32 маршалит между процессами.
//! `EM_REPLACESEL` заменяет выделение и сохраняет возможность отмены (Ctrl+Z).

use std::mem::size_of;

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW,
    GetWindowThreadProcessId, IsWindow, SendMessageW, GUITHREADINFO, GWL_STYLE,
};

use crate::winutil::wide;

const EM_GETSEL: u32 = 0x00B0;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_GETPASSWORDCHAR: u32 = 0x00D2;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const ES_READONLY: u32 = 0x0800;
const ES_PASSWORD: u32 = 0x0020;
const MAX_EDIT_TEXT_UNITS: usize = 65_535;

/// Результат чтения выделения из Win32 Edit-контрола.
pub enum EditSelection {
    /// Выделенный текст и окно контрола для его замены.
    Text { hwnd: HWND, text: String },
    /// Это Edit-контрол, но выделения нет либо он только для чтения/пароль.
    Stop,
    /// Фокус не на классическом Edit-контроле.
    Unsupported,
}

fn focused_control() -> Option<HWND> {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        let thread_id = GetWindowThreadProcessId(foreground, &mut process_id);
        if thread_id == 0 {
            return None;
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(thread_id, &mut info) == 0 {
            return None;
        }
        if info.hwndFocus.is_null() {
            None
        } else {
            Some(info.hwndFocus)
        }
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return String::new();
    }
    let length = (length as usize).min(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

/// Читает выделенный текст из Edit-контрола в фокусе.
pub fn read_selection() -> EditSelection {
    let Some(hwnd) = focused_control() else {
        return EditSelection::Unsupported;
    };
    if !class_name(hwnd).eq_ignore_ascii_case("Edit") {
        return EditSelection::Unsupported;
    }

    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if style & (ES_READONLY | ES_PASSWORD) != 0 {
            return EditSelection::Stop;
        }
        // EM_GETPASSWORDCHAR: ненулевой результат означает поле пароля.
        if SendMessageW(hwnd, EM_GETPASSWORDCHAR, 0, 0) != 0 {
            return EditSelection::Stop;
        }

        let length = SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0) as usize;
        // EM_GETSEL без указателей возвращает 16-битные позиции; для длинных
        // документов используем UI Automation или резервный способ.
        if length > MAX_EDIT_TEXT_UNITS {
            return EditSelection::Unsupported;
        }

        let packed = SendMessageW(hwnd, EM_GETSEL, 0, 0) as u32;
        let start = (packed & 0xFFFF) as usize;
        let end = ((packed >> 16) & 0xFFFF) as usize;
        if start >= end {
            return EditSelection::Stop;
        }
        if end > length {
            return EditSelection::Unsupported;
        }

        let mut units = vec![0u16; length + 1];
        let copied = SendMessageW(
            hwnd,
            WM_GETTEXT,
            (length + 1) as WPARAM,
            units.as_mut_ptr() as LPARAM,
        ) as usize;
        if copied < end {
            return EditSelection::Unsupported;
        }

        let text = String::from_utf16_lossy(&units[start..end]);
        if text.is_empty() {
            EditSelection::Stop
        } else {
            EditSelection::Text { hwnd, text }
        }
    }
}

/// Заменяет текущее выделение в Edit-контроле текстом (с возможностью отмены).
pub fn replace_selection(hwnd: HWND, text: &str) -> bool {
    unsafe {
        if IsWindow(hwnd) == 0 {
            return false;
        }
        let wide_text = wide(text);
        let result = SendMessageW(hwnd, EM_REPLACESEL, 1, wide_text.as_ptr() as LPARAM);
        result != 0
    }
}
