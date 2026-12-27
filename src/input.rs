use std::mem::size_of;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL,
    MOD_SHIFT, VIRTUAL_KEY, VK_BACK, VK_C, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO, GUI_INMENUMODE,
    GUI_INMOVESIZE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE,
};

use crate::config::Hotkey;

fn keyboard_input(vk: u16, key_up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
    let flags = if key_up { KEYEVENTF_KEYUP } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk as VIRTUAL_KEY,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Отправляет Ctrl+<key> одним пакетом SendInput.
fn send_ctrl_combo(key: u16) -> bool {
    let inputs = [
        keyboard_input(VK_LCONTROL, false),
        keyboard_input(key, false),
        keyboard_input(key, true),
        keyboard_input(VK_LCONTROL, true),
    ];
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    sent == inputs.len() as u32
}

pub fn send_copy() -> bool {
    send_ctrl_combo(VK_C)
}

pub fn send_paste() -> bool {
    send_ctrl_combo(VK_V)
}

fn unicode_input(unit: u16, key_up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    sent == inputs.len() as u32
}

fn push_key_tap(events: &mut Vec<INPUT>, vk: u16) {
    events.push(keyboard_input(vk, false));
    events.push(keyboard_input(vk, true));
}

fn push_unicode_char(events: &mut Vec<INPUT>, ch: char) {
    let mut units = [0u16; 2];
    for unit in ch.encode_utf16(&mut units) {
        events.push(unicode_input(*unit, false));
        events.push(unicode_input(*unit, true));
    }
}

/// Удаляет текущее выделение клавишей Backspace (без буфера обмена).
pub fn delete_selection() -> bool {
    let inputs = [
        keyboard_input(VK_BACK, false),
        keyboard_input(VK_BACK, true),
    ];
    send_inputs(&inputs)
}

/// Вводит текст как Unicode-символы через SendInput, не используя буфер обмена
/// и не завися от активной раскладки. Переводы строк вводятся как Enter.
pub fn type_text(text: &str) -> bool {
    let mut events: Vec<INPUT> = Vec::with_capacity(128);
    let mut chars = text.chars().peekable();
    let mut all_sent = true;

    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                push_key_tap(&mut events, VK_RETURN);
            }
            '\n' => push_key_tap(&mut events, VK_RETURN),
            _ => push_unicode_char(&mut events, ch),
        }

        if events.len() >= 128 {
            if !send_inputs(&events) {
                all_sent = false;
                break;
            }
            events.clear();
        }
    }

    if all_sent && !events.is_empty() {
        all_sent = send_inputs(&events);
    }
    all_sent
}

fn is_down(vk: i32) -> bool {
    (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
}

/// Модификаторы, которые физически удерживаются прямо сейчас.
pub fn pressed_modifiers() -> u32 {
    let mut modifiers = 0u32;
    if is_down(VK_LCONTROL as i32) || is_down(VK_RCONTROL as i32) {
        modifiers |= MOD_CONTROL;
    }
    if is_down(VK_LMENU as i32) || is_down(VK_RMENU as i32) {
        modifiers |= MOD_ALT;
    }
    if is_down(VK_LSHIFT as i32) || is_down(VK_RSHIFT as i32) {
        modifiers |= MOD_SHIFT;
    }
    modifiers
}

fn is_modifier_key(vk: u16) -> bool {
    matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

/// Ждёт, пока пользователь отпустит клавиши горячей комбинации и модификаторы.
/// Это важно: иначе, например, при удержанном Alt вставка превратится в Alt+V.
pub fn wait_for_keys_released(hotkey: Hotkey, timeout: Duration) {
    let mut keys: Vec<i32> = vec![
        VK_LCONTROL as i32,
        VK_RCONTROL as i32,
        VK_LMENU as i32,
        VK_RMENU as i32,
        VK_LSHIFT as i32,
        VK_RSHIFT as i32,
        VK_LWIN as i32,
        VK_RWIN as i32,
    ];
    if !is_modifier_key(hotkey.vk) {
        keys.push(hotkey.vk as i32);
    }

    let started = Instant::now();
    loop {
        if !keys.iter().any(|&vk| is_down(vk)) {
            break;
        }
        if started.elapsed() >= timeout {
            break;
        }
        thread::sleep(Duration::from_millis(8));
    }
    // Небольшая пауза, чтобы отпускание клавиш точно дошло до очереди ввода.
    thread::sleep(Duration::from_millis(30));
}

/// Если после нажатия Alt активное приложение вошло в режим меню (так делают
/// многие классические программы), нажатие Ctrl+C уйдёт в меню, а не в поле
/// ввода. В этом случае мягко выходим из меню клавишей Esc, сохраняя выделение.
/// Возвращает true, если Esc был отправлен.
pub fn dismiss_foreground_menu_mode() -> bool {
    fn menu_mode_active() -> Option<u32> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut process_id = 0u32;
            let thread_id = GetWindowThreadProcessId(hwnd, &mut process_id);
            if thread_id == 0 {
                return None;
            }
            let mut info: GUITHREADINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            if GetGUIThreadInfo(thread_id, &mut info) == 0 {
                return None;
            }
            let menu_flags =
                GUI_INMENUMODE | GUI_SYSTEMMENUMODE | GUI_POPUPMENUMODE | GUI_INMOVESIZE;
            Some(info.flags & menu_flags)
        }
    }

    // Даём целевому приложению обработать отпускание Alt: режим меню
    // включается уже после того, как клавиша физически отпущена.
    thread::sleep(Duration::from_millis(90));

    let mut dismissed = false;
    for attempt in 0..4 {
        match menu_mode_active() {
            Some(flags) if flags != 0 => {
                let inputs = [
                    keyboard_input(VK_ESCAPE, false),
                    keyboard_input(VK_ESCAPE, true),
                ];
                unsafe {
                    let _ = SendInput(
                        inputs.len() as u32,
                        inputs.as_ptr(),
                        size_of::<INPUT>() as i32,
                    );
                }
                dismissed = true;
                thread::sleep(Duration::from_millis(70));
            }
            Some(_) => {
                // Меню уже не активно. Если Esc только что отправлен, даём
                // приложению вернуть фокус в поле ввода.
                if dismissed || attempt > 0 {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            None => break,
        }
    }
    dismissed
}

/// Определяет, включена ли русская раскладка в потоке активного окна.
/// Нужно только для текста без букв (например, «№;») в автоматическом режиме.
pub fn foreground_layout_is_russian() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut process_id = 0u32;
        let thread_id = GetWindowThreadProcessId(hwnd, &mut process_id);
        if thread_id == 0 {
            return false;
        }
        let hkl = GetKeyboardLayout(thread_id);
        let language_id = (hkl as usize) & 0xFFFF;
        (language_id & 0x3FF) == 0x19
    }
}
