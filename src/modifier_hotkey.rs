//! Глобальная горячая клавиша только из модификаторов (например, Ctrl + Alt).
//!
//! `RegisterHotKey` не умеет надёжно обрабатывать сочетания без обычной клавиши,
//! поэтому для них используется низкоуровневый хук клавиатуры `WH_KEYBOARD_LL`.
//! Хук не перехватывает и не блокирует нажатия: он лишь отслеживает, что нужные
//! модификаторы были зажаты и отпущены без нажатия других клавиш. В этом случае
//! главному окну отправляется `WM_APP_MODIFIER_HOTKEY`.
//!
//! Если во время удержания комбинации нажать любую другую клавишу (например,
//! Ctrl+Alt+C или Ctrl+Alt+Del), срабатывание не происходит — обычные сочетания
//! с этими модификаторами продолжают работать.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::config::{
    ALLOWED_MODIFIERS, MOD_ALT_KEY as MOD_ALT, MOD_CTRL, MOD_SHIFT_KEY as MOD_SHIFT,
};

/// Сообщение главному окну о срабатывании сочетания из модификаторов.
pub const WM_APP_MODIFIER_HOTKEY: u32 = WM_APP + 3;

const KEY_LCONTROL_BIT: u32 = 1 << 0;
const KEY_RCONTROL_BIT: u32 = 1 << 1;
const KEY_LMENU_BIT: u32 = 1 << 2;
const KEY_RMENU_BIT: u32 = 1 << 3;
const KEY_LSHIFT_BIT: u32 = 1 << 4;
const KEY_RSHIFT_BIT: u32 = 1 << 5;

static TARGET_MODIFIERS: AtomicU32 = AtomicU32::new(0);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static KEYS_DOWN: AtomicU32 = AtomicU32::new(0);
static ARMED: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);

fn key_bit(vk: u16) -> Option<u32> {
    let bit = match vk {
        VK_LCONTROL | VK_CONTROL => KEY_LCONTROL_BIT,
        VK_RCONTROL => KEY_RCONTROL_BIT,
        VK_LMENU | VK_MENU => KEY_LMENU_BIT,
        VK_RMENU => KEY_RMENU_BIT,
        VK_LSHIFT | VK_SHIFT => KEY_LSHIFT_BIT,
        VK_RSHIFT => KEY_RSHIFT_BIT,
        _ => return None,
    };
    Some(bit)
}

fn modifiers_from_keys(keys: u32) -> u32 {
    let mut modifiers = 0u32;
    if keys & (KEY_LCONTROL_BIT | KEY_RCONTROL_BIT) != 0 {
        modifiers |= MOD_CTRL;
    }
    if keys & (KEY_LMENU_BIT | KEY_RMENU_BIT) != 0 {
        modifiers |= MOD_ALT;
    }
    if keys & (KEY_LSHIFT_BIT | KEY_RSHIFT_BIT) != 0 {
        modifiers |= MOD_SHIFT;
    }
    modifiers
}

fn reset_state() {
    KEYS_DOWN.store(0, Ordering::Relaxed);
    ARMED.store(false, Ordering::Relaxed);
    DIRTY.store(false, Ordering::Relaxed);
}

/// Устанавливает низкоуровневый хук клавиатуры для сочетания `modifiers`.
/// Возвращает хук, который нужно передать в [`uninstall`], либо `None` при ошибке.
pub fn install(instance: HINSTANCE, hwnd: HWND, modifiers: u32) -> Option<HHOOK> {
    let target = modifiers & ALLOWED_MODIFIERS;
    if target.count_ones() < 2 {
        return None;
    }

    TARGET_MODIFIERS.store(target, Ordering::Relaxed);
    MAIN_HWND.store(hwnd as isize, Ordering::Relaxed);
    reset_state();

    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), instance, 0) };
    if hook.is_null() {
        TARGET_MODIFIERS.store(0, Ordering::Relaxed);
        MAIN_HWND.store(0, Ordering::Relaxed);
        None
    } else {
        Some(hook)
    }
}

/// Снимает хук и сбрасывает состояние распознавания.
pub fn uninstall(hook: HHOOK) {
    TARGET_MODIFIERS.store(0, Ordering::Relaxed);
    MAIN_HWND.store(0, Ordering::Relaxed);
    reset_state();
    if !hook.is_null() {
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
}

fn handle_key(vk: u16, down: bool) {
    let target = TARGET_MODIFIERS.load(Ordering::Relaxed);
    if target == 0 {
        return;
    }

    let Some(bit) = key_bit(vk) else {
        // Любая обычная клавиша во время удержания комбинации отменяет
        // срабатывание: Ctrl+Alt+C, Ctrl+Alt+Del и т. п. не должны запускать перевод.
        if down {
            let keys = KEYS_DOWN.load(Ordering::Relaxed);
            if ARMED.load(Ordering::Relaxed) && modifiers_from_keys(keys) == target {
                DIRTY.store(true, Ordering::Relaxed);
            }
        }
        return;
    };

    let old_keys = KEYS_DOWN.load(Ordering::Relaxed);

    if down {
        // Автоповтор уже зажатого модификатора не должен перевзводить комбинацию.
        if old_keys & bit != 0 {
            return;
        }
        let old_mods = modifiers_from_keys(old_keys);
        let new_keys = old_keys | bit;
        KEYS_DOWN.store(new_keys, Ordering::Relaxed);
        let new_mods = modifiers_from_keys(new_keys);

        if new_mods == target && old_mods != target {
            ARMED.store(true, Ordering::Relaxed);
            DIRTY.store(false, Ordering::Relaxed);
        } else if new_mods != target {
            // Нажали лишний модификатор (например, Shift при цели Ctrl+Alt).
            ARMED.store(false, Ordering::Relaxed);
            DIRTY.store(false, Ordering::Relaxed);
        }
    } else {
        if old_keys & bit == 0 {
            return;
        }
        KEYS_DOWN.store(old_keys & !bit, Ordering::Relaxed);
        let was_armed = ARMED.swap(false, Ordering::Relaxed);
        let was_dirty = DIRTY.swap(false, Ordering::Relaxed);

        // Комбинация была зажата полностью и без посторонних клавиш.
        // Отпускание первого модификатора завершает жест.
        if was_armed && !was_dirty {
            let hwnd = MAIN_HWND.load(Ordering::Relaxed) as HWND;
            if !hwnd.is_null() {
                unsafe {
                    PostMessageW(hwnd, WM_APP_MODIFIER_HOTKEY, 0, 0);
                }
            }
        }
    }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lparam != 0 && TARGET_MODIFIERS.load(Ordering::Relaxed) != 0 {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        let message = wparam as u32;
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let up = message == WM_KEYUP || message == WM_SYSKEYUP;
        if down || up {
            handle_key(info.vkCode as u16, down);
        }
    }
    // Клавиши не подавляем: приложения и Windows получают их как обычно.
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_bits_map_to_expected_masks() {
        let ctrl_alt = KEY_LCONTROL_BIT | KEY_RMENU_BIT;
        assert_eq!(modifiers_from_keys(ctrl_alt), MOD_CTRL | MOD_ALT);
        let ctrl_shift = KEY_RCONTROL_BIT | KEY_LSHIFT_BIT;
        assert_eq!(modifiers_from_keys(ctrl_shift), MOD_CTRL | MOD_SHIFT);
        let all = KEY_LMENU_BIT | KEY_RSHIFT_BIT | KEY_LCONTROL_BIT;
        assert_eq!(modifiers_from_keys(all), MOD_CTRL | MOD_ALT | MOD_SHIFT);
        assert_eq!(key_bit(VK_LCONTROL), Some(KEY_LCONTROL_BIT));
        assert_eq!(key_bit(VK_RMENU), Some(KEY_RMENU_BIT));
        assert_eq!(key_bit(VK_RSHIFT), Some(KEY_RSHIFT_BIT));
        assert_eq!(key_bit(0x41), None);
    }
}
