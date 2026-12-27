#![cfg_attr(not(test), windows_subsystem = "windows")]

mod autostart;
mod clipboard;
mod config;
mod edit_control;
mod input;
mod mapping;
mod modifier_hotkey;
mod settings;
mod uia;
mod version;
mod winutil;

use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_LINK_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowThreadProcessId, IsChild, IsDialogMessageW,
    IsWindow, LoadCursorW, LoadIconW, LoadImageW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem,
    SetWindowLongPtrW, TrackPopupMenuEx, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HHOOK, HICON, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR,
    MB_ICONERROR, MB_OK, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
    WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_NULL, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WNDCLASSEXW, WS_OVERLAPPED,
};

use config::{Config, Hotkey};
use edit_control::EditSelection;
use modifier_hotkey::WM_APP_MODIFIER_HOTKEY;
use settings::SettingsValues;
use uia::{Uia, UiaSelection};
use winutil::{copy_to_fixed, debug_log, wide};

const MAIN_CLASS: &str = "Herobora.MainWindow";
const MAIN_TITLE: &str = "Herobora";
const ICON_RESOURCE_ID: usize = 1;
const MUTEX_NAME: &str = "Local\\Herobora.SingleInstance.v1";

const HOTKEY_ID: i32 = 1;
const TRAY_ICON_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 10;
pub const WM_APP_SETTINGS_CLOSED: u32 = WM_APP + 1;
pub const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 2;

const IDM_TOGGLE: usize = 0x1001;
const IDM_SETTINGS: usize = 0x1002;
const IDM_EXIT: usize = 0x1003;

struct AppState {
    hwnd: HWND,
    instance: HINSTANCE,
    config: Config,
    config_dir: PathBuf,
    tray_icon: HICON,
    /// UI Automation для чтения выделенного текста без буфера обмена.
    uia: Option<Uia>,
    tray_added: bool,
    hotkey_registered: bool,
    /// Хук для сочетания только из модификаторов (Ctrl + Alt и т. п.);
    /// NULL, если активно обычное сочетание с клавишей или перевод выключен.
    modifier_hook: HHOOK,
    settings_hwnd: HWND,
    settings_open: bool,
    exiting: bool,
    taskbar_created_msg: u32,
}

fn app_ptr(hwnd: HWND) -> *mut AppState {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState }
}

fn tray_tip(config: &Config) -> String {
    let state = if config.enabled {
        "включено"
    } else {
        "выключено"
    };
    format!(
        "Herobora — перевод раскладки ({}; {})",
        state,
        config.hotkey().display()
    )
}

unsafe fn load_icon(instance: HINSTANCE, width: i32, height: i32) -> HICON {
    let icon = LoadImageW(
        instance,
        ICON_RESOURCE_ID as *const u16,
        IMAGE_ICON,
        width,
        height,
        LR_DEFAULTCOLOR,
    );
    if icon.is_null() {
        LoadIconW(instance, IDI_APPLICATION)
    } else {
        icon as HICON
    }
}

unsafe fn add_tray(state: &mut AppState) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: state.hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: state.tray_icon,
        ..Default::default()
    };
    let tip = tray_tip(&state.config);
    copy_to_fixed(&mut data.szTip, &tip);

    let added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
    debug_log(&format!("tray: NIM_ADD ok={added}"));
    if added {
        state.tray_added = true;
    }
}

unsafe fn remove_tray(state: &mut AppState) {
    if !state.tray_added {
        return;
    }
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: state.hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    let removed = Shell_NotifyIconW(NIM_DELETE, &data) != 0;
    debug_log(&format!("tray: NIM_DELETE ok={removed}"));
    state.tray_added = false;
}

unsafe fn update_tray(state: &mut AppState) {
    if !state.tray_added {
        add_tray(state);
        return;
    }

    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: state.hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_TIP,
        ..Default::default()
    };
    let tip = tray_tip(&state.config);
    copy_to_fixed(&mut data.szTip, &tip);

    if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
        // Значок мог пропасть после перезапуска Explorer — пробуем добавить заново.
        state.tray_added = false;
        add_tray(state);
    }
}

unsafe fn show_tray_balloon(state: &AppState, title: &str, text: &str) {
    if !state.tray_added {
        return;
    }
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: state.hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_WARNING,
        ..Default::default()
    };
    copy_to_fixed(&mut data.szInfoTitle, title);
    copy_to_fixed(&mut data.szInfo, text);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
}

/// Снимает активную горячую клавишу: и обычную (RegisterHotKey), и хук
/// для сочетаний только из модификаторов.
fn remove_active_hotkey(state: &mut AppState) {
    if !state.modifier_hook.is_null() {
        modifier_hotkey::uninstall(state.modifier_hook);
        state.modifier_hook = null_mut();
    }
    if !state.hwnd.is_null() {
        unsafe {
            let _ = UnregisterHotKey(state.hwnd, HOTKEY_ID);
        }
    }
    state.hotkey_registered = false;
}

/// Включает горячую клавишу: обычное сочетание регистрирует через
/// RegisterHotKey, сочетание только из модификаторов — через хук клавиатуры.
fn activate_hotkey(state: &mut AppState, hotkey: Hotkey) -> bool {
    if hotkey.is_modifier_only() {
        match modifier_hotkey::install(state.instance, state.hwnd, hotkey.modifiers) {
            Some(hook) => {
                state.modifier_hook = hook;
                true
            }
            None => false,
        }
    } else {
        unsafe {
            RegisterHotKey(
                state.hwnd,
                HOTKEY_ID,
                hotkey.modifiers | MOD_NOREPEAT,
                hotkey.vk as u32,
            ) != 0
        }
    }
}

fn hotkey_activation_error(hotkey: &Hotkey) -> String {
    if hotkey.is_modifier_only() {
        format!(
            "Не удалось установить обработчик сочетания {}.\nПопробуйте перезапустить Herobora или выбрать другое сочетание.",
            hotkey.display()
        )
    } else {
        format!(
            "Не удалось зарегистрировать сочетание {}.\nВозможно, его уже использует другая программа. Откройте настройки и выберите другое сочетание.",
            hotkey.display()
        )
    }
}

/// Регистрирует или снимает глобальную горячую клавишу в зависимости от
/// состояния приложения. Возвращает false, только если клавишу не удалось
/// зарегистрировать.
fn sync_hotkey(state: &mut AppState, report_error: bool) -> bool {
    let want = state.config.enabled && !state.settings_open && !state.exiting;

    if !want {
        remove_active_hotkey(state);
        return true;
    }

    if state.hotkey_registered {
        return true;
    }

    let hotkey = state.config.hotkey();
    if activate_hotkey(state, hotkey) {
        state.hotkey_registered = true;
        return true;
    }

    if report_error {
        let message = hotkey_activation_error(&hotkey);
        unsafe {
            show_tray_balloon(state, "Herobora", &message);
        }
    }
    false
}

unsafe fn show_tray_menu(state_ptr: *mut AppState) {
    let hwnd = (*state_ptr).hwnd;
    let enabled = (*state_ptr).config.enabled;

    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }

    let toggle_flags = MF_STRING | if enabled { MF_CHECKED } else { MF_UNCHECKED };
    let toggle = wide("Включить/выключить");
    let settings = wide("Настройки");
    let exit = wide("Выход");

    AppendMenuW(menu, toggle_flags, IDM_TOGGLE, toggle.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, IDM_SETTINGS, settings.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, IDM_EXIT, exit.as_ptr());
    SetMenuDefaultItem(menu, IDM_SETTINGS as u32, 0);

    let mut point = POINT::default();
    GetCursorPos(&mut point);
    SetForegroundWindow(hwnd);
    let _ = TrackPopupMenuEx(
        menu,
        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
        point.x,
        point.y,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

fn toggle_enabled(state_ptr: *mut AppState) {
    let state = unsafe { &mut *state_ptr };

    if state.config.enabled {
        state.config.enabled = false;
        sync_hotkey(state, false);
        let saved = config::save_config(&state.config_dir, &state.config);
        unsafe {
            update_tray(state);
            if let Err(error) = saved {
                show_tray_balloon(
                    state,
                    "Herobora",
                    &format!("Не удалось сохранить настройки: {error}"),
                );
            }
        }
        return;
    }

    let hotkey = state.config.hotkey();
    state.config.enabled = true;
    if !sync_hotkey(state, false) {
        state.config.enabled = false;
        unsafe {
            update_tray(state);
            show_tray_balloon(
                state,
                "Herobora",
                &format!(
                    "Не удалось включить Herobora: сочетание {} уже занято другой программой. Откройте настройки и выберите другое.",
                    hotkey.display()
                ),
            );
        }
        return;
    }

    let saved = config::save_config(&state.config_dir, &state.config);
    unsafe {
        update_tray(state);
        if let Err(error) = saved {
            show_tray_balloon(
                state,
                "Herobora",
                &format!("Не удалось сохранить настройки: {error}"),
            );
        }
    }
}

fn open_settings_dialog(state: &mut AppState) {
    unsafe {
        if !state.settings_hwnd.is_null() && IsWindow(state.settings_hwnd) != 0 {
            SetForegroundWindow(state.settings_hwnd);
            return;
        }
    }

    state.settings_open = true;
    state.settings_hwnd = null_mut();
    // Пока диалог открыт, глобальная комбинация не перехватывается: так её
    // можно свободно ввести в поле настроек.
    sync_hotkey(state, false);

    match settings::open_settings(state.hwnd, state.instance, &state.config) {
        Some(hwnd) => state.settings_hwnd = hwnd,
        None => {
            state.settings_open = false;
            sync_hotkey(state, false);
            unsafe {
                show_tray_balloon(state, "Herobora", "Не удалось открыть окно настроек.");
            }
        }
    }
}

/// Вызывается из окна настроек при нажатии «Сохранить».
pub fn apply_settings_from_dialog(
    main_hwnd: HWND,
    values: &SettingsValues,
) -> Result<Vec<String>, String> {
    let pointer = app_ptr(main_hwnd);
    if pointer.is_null() {
        return Err("Внутренняя ошибка: окно приложения недоступно.".to_string());
    }
    let state = unsafe { &mut *pointer };

    let new_hotkey = values.hotkey;
    new_hotkey.validate()?;

    // Пока диалог открыт, старая комбинация снята. Пробуем включить новую.
    remove_active_hotkey(state);

    if !activate_hotkey(state, new_hotkey) {
        return Err(hotkey_activation_error(&new_hotkey));
    }

    if state.config.enabled {
        state.hotkey_registered = true;
    } else {
        // При выключенном переводе комбинацию не удерживаем, но её доступность уже проверили.
        remove_active_hotkey(state);
    }

    state.config.set_hotkey(new_hotkey);
    state.config.direction = values.direction;
    state.config.never_use_clipboard = values.never_use_clipboard;

    let mut warnings = Vec::new();
    let old_autostart = state.config.autostart;
    if values.autostart != old_autostart || values.autostart {
        match autostart::set_autostart(values.autostart) {
            Ok(()) => state.config.autostart = values.autostart,
            Err(error) => warnings.push(format!("Не удалось изменить автозапуск: {error}")),
        }
    }

    if let Err(error) = config::save_config(&state.config_dir, &state.config) {
        warnings.push(format!(
            "Настройки применены в текущем сеансе, но сохранить их не удалось: {error}"
        ));
    }

    unsafe {
        update_tray(state);
    }

    Ok(warnings)
}

fn exit_app(state: &mut AppState) {
    if state.exiting {
        return;
    }
    state.exiting = true;

    cleanup_runtime(state);

    unsafe {
        if !state.settings_hwnd.is_null() && IsWindow(state.settings_hwnd) != 0 {
            DestroyWindow(state.settings_hwnd);
        }
        state.settings_hwnd = null_mut();
        state.settings_open = false;
        DestroyWindow(state.hwnd);
    }
}

fn cleanup_runtime(state: &mut AppState) {
    remove_active_hotkey(state);
    unsafe {
        remove_tray(state);
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name)
        .map(|value| !value.is_empty() && value != "0")
        .unwrap_or(false)
}

fn uia_disabled_by_env() -> bool {
    env_flag("HEROBORA_DISABLE_UIA")
}

fn force_clipboard_by_env() -> bool {
    env_flag("HEROBORA_FORCE_CLIPBOARD")
}

/// Основной сценарий перевода выделенного текста.
///
/// Сначала пробуем обойтись без буфера обмена: читаем выделение через
/// UI Automation, удаляем его Backspace и вводим перевод Unicode-символами.
/// Если приложение не отдаёт выделенный текст через UI Automation, используем
/// резервный способ через буфер обмена с полным сохранением и восстановлением
/// его прежнего содержимого (включая изображения).
fn handle_hotkey(state: &mut AppState) {
    if !state.config.enabled || state.settings_open || state.exiting {
        return;
    }

    let hotkey = state.config.hotkey();
    let preference = state.config.direction;
    let owner = state.hwnd;

    debug_log(&format!(
        "hotkey: start hotkey={} enabled={} seq={}",
        hotkey.display(),
        state.config.enabled,
        clipboard::sequence()
    ));

    // 1. Ждём, пока пользователь отпустит клавиши комбинации, чтобы ввод
    //    не превратился, например, в Alt+V.
    input::wait_for_keys_released(hotkey, Duration::from_millis(2500));
    if input::dismiss_foreground_menu_mode() {
        debug_log("hotkey: dismissed foreground menu mode with Escape");
    }

    let active_layout_is_russian = input::foreground_layout_is_russian();
    let force_clipboard = force_clipboard_by_env();

    if !force_clipboard {
        // 2a. Классические Win32 Edit-контролы («Блокнот» и др.): читаем и заменяем
        //     выделение сообщениями окна, вообще не трогая буфер обмена.
        match edit_control::read_selection() {
            EditSelection::Text { hwnd, text } => {
                let translated = mapping::translate(&text, preference, active_layout_is_russian);
                debug_log(&format!(
                    "hotkey: edit control source={text:?} translated={translated:?}"
                ));
                if translated.is_empty() || translated == text {
                    debug_log("hotkey: edit translation unchanged, nothing to do");
                    return;
                }
                if edit_control::replace_selection(hwnd, &translated) {
                    debug_log("hotkey: edit selection replaced without clipboard");
                    return;
                }
                debug_log("hotkey: edit replace failed, falling back to clipboard");
            }
            EditSelection::Stop => {
                debug_log("hotkey: edit control has no editable selection, nothing to do");
                return;
            }
            EditSelection::Unsupported => {}
        }

        // 2b. UI Automation TextPattern (Word, браузеры, Electron и т. п.).
        //     Выделение читается через UIA, затем удаляется Backspace и вводится
        //     перевод Unicode-символами — буфер обмена также не используется.
        if !uia_disabled_by_env() {
            if let Some(uia) = state.uia.as_ref() {
                match uia.selected_editable_text() {
                    UiaSelection::Text(source) => {
                        let translated =
                            mapping::translate(&source, preference, active_layout_is_russian);
                        debug_log(&format!(
                            "hotkey: uia source={source:?} translated={translated:?}"
                        ));

                        if translated.is_empty() || translated == source {
                            debug_log("hotkey: uia translation unchanged, nothing to do");
                            return;
                        }

                        // Сначала удаляем выделение. Если SendInput заблокирован (например,
                        // окно запущено от администратора), выделение ещё цело — можно
                        // безопасно перейти к резервному способу через буфер.
                        if input::delete_selection() {
                            let typed = input::type_text(&translated);
                            debug_log(&format!(
                                "hotkey: uia replaced selection without clipboard, typed={typed}"
                            ));
                            return;
                        }
                        debug_log("hotkey: uia delete_selection failed, falling back to clipboard");
                    }
                    UiaSelection::Stop => {
                        debug_log("hotkey: uia selection is empty or read-only, nothing to do");
                        return;
                    }
                    UiaSelection::Unsupported => {
                        debug_log(
                            "hotkey: uia unsupported for this selection, falling back to clipboard",
                        );
                    }
                }
            }
        }
    }

    // 3. Резервный путь — через буфер обмена с сохранением его содержимого.
    //    В строгом режиме («Не использовать буфер обмена») сюда не попадаем:
    //    если приложение не поддерживает прямой способ, ничего не делаем.
    if state.config.never_use_clipboard {
        debug_log("hotkey: clipboard fallback disabled by settings, nothing to do");
        return;
    }

    let mut snapshot = clipboard::snapshot(owner);
    let sequence_before = clipboard::sequence();
    debug_log(&format!(
        "hotkey: clipboard fallback, snapshot_formats={:?} snapshot_bitmaps={:?} seq_before={}",
        snapshot.as_ref().map(|item| item.memory_format_count()),
        snapshot.as_ref().map(|item| item.bitmap_count()),
        sequence_before
    ));

    // Копируем выделенный текст.
    if !input::send_copy() {
        debug_log("hotkey: send_copy failed");
        return;
    }
    if !clipboard::wait_for_change(sequence_before, Duration::from_millis(900)) {
        // Буфер не изменился: скорее всего, ничего не выделено.
        debug_log("hotkey: clipboard did not change after Ctrl+C (no selection?)");
        return;
    }
    let sequence_after_copy = clipboard::sequence();

    let Some(source) = clipboard::read_text(owner) else {
        debug_log("hotkey: no unicode text on clipboard after copy");
        restore_if_unchanged(owner, snapshot.as_mut(), sequence_after_copy);
        return;
    };
    debug_log(&format!(
        "hotkey: copied seq={} source={:?}",
        sequence_after_copy, source
    ));

    let translated = mapping::translate(&source, preference, active_layout_is_russian);

    if translated.is_empty() || translated == source {
        debug_log(&format!(
            "hotkey: translation unchanged (direction={:?}, active_ru={})",
            preference, active_layout_is_russian
        ));
        restore_if_unchanged(owner, snapshot.as_mut(), sequence_after_copy);
        return;
    }

    // Кладём перевод в буфер и вставляем его поверх выделения.
    if !clipboard::write_text(owner, &translated) {
        debug_log("hotkey: write_text failed");
        restore_if_unchanged(owner, snapshot.as_mut(), sequence_after_copy);
        return;
    }
    let our_sequence = clipboard::sequence();
    debug_log(&format!(
        "hotkey: translated={:?} wrote seq={}",
        translated, our_sequence
    ));
    clipboard::wait_before_paste();

    let pasted = input::send_paste();
    if pasted {
        clipboard::wait_after_paste();
    }
    debug_log(&format!(
        "hotkey: paste sent={} seq_now={}",
        pasted,
        clipboard::sequence()
    ));

    // Возвращаем прежний буфер, если только его не изменило само
    // вставляемое приложение или другое приложение.
    if let Some(snapshot) = snapshot.as_mut() {
        if clipboard::sequence() == our_sequence {
            clipboard::restore(owner, snapshot);
            debug_log(&format!(
                "hotkey: restored snapshot seq={}",
                clipboard::sequence()
            ));
        } else {
            debug_log("hotkey: clipboard changed by someone else, skip restore");
        }
    }
}

fn restore_if_unchanged(
    owner: HWND,
    snapshot: Option<&mut clipboard::ClipboardSnapshot>,
    expected_sequence: u32,
) {
    if let Some(snapshot) = snapshot {
        if clipboard::sequence() == expected_sequence {
            clipboard::restore(owner, snapshot);
        }
    }
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let create = &*(lparam as *const CREATESTRUCTW);
        if !create.lpCreateParams.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        return 0;
    }

    let pointer = app_ptr(hwnd);
    if pointer.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_TRAY => {
            let event = lparam as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_tray_menu(pointer);
            } else if event == WM_LBUTTONDBLCLK {
                let state = &mut *pointer;
                open_settings_dialog(state);
            }
            0
        }
        WM_CONTEXTMENU => {
            show_tray_menu(pointer);
            0
        }
        WM_COMMAND => {
            let state = &mut *pointer;
            let id = wparam & 0xFFFF;
            match id {
                IDM_TOGGLE => toggle_enabled(pointer),
                IDM_SETTINGS => open_settings_dialog(state),
                IDM_EXIT => {
                    exit_app(&mut *pointer);
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_ID {
                let state = &mut *pointer;
                handle_hotkey(state);
            }
            0
        }
        WM_APP_MODIFIER_HOTKEY => {
            let state = &mut *pointer;
            if state.config.enabled && !state.settings_open && !state.exiting {
                // На время перевода снимаем низкоуровневый хук: обработка текста
                // может занять больше времени, чем допускает LowLevelHooksTimeout,
                // и Windows иначе могла бы сама удалить хук.
                let had_hook = !state.modifier_hook.is_null();
                if had_hook {
                    modifier_hotkey::uninstall(state.modifier_hook);
                    state.modifier_hook = null_mut();
                }

                handle_hotkey(state);

                // Возвращаем хук после завершения перевода.
                if had_hook
                    && state.config.enabled
                    && !state.settings_open
                    && !state.exiting
                    && state.hotkey_registered
                {
                    let hotkey = state.config.hotkey();
                    match modifier_hotkey::install(state.instance, state.hwnd, hotkey.modifiers) {
                        Some(hook) => state.modifier_hook = hook,
                        None => {
                            state.hotkey_registered = false;
                            show_tray_balloon(
                                state,
                                "Herobora",
                                &format!(
                                    "Не удалось восстановить обработчик сочетания {}.\nОткройте настройки или переключите Herobora, чтобы попробовать снова.",
                                    hotkey.display()
                                ),
                            );
                        }
                    }
                }
            }
            0
        }
        WM_APP_SETTINGS_CLOSED => {
            let state = &mut *pointer;
            state.settings_hwnd = null_mut();
            state.settings_open = false;
            if !state.exiting {
                sync_hotkey(state, true);
            }
            0
        }
        WM_APP_OPEN_SETTINGS => {
            let state = &mut *pointer;
            open_settings_dialog(state);
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                exit_app(&mut *pointer);
            }
            0
        }
        WM_CLOSE => {
            exit_app(&mut *pointer);
            0
        }
        WM_DESTROY => {
            let state = &mut *pointer;
            cleanup_runtime(state);
            PostQuitMessage(0);
            0
        }
        _ => {
            let state = &mut *pointer;
            if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
                state.tray_added = false;
                add_tray(state);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn show_fatal_error(message: &str) {
    unsafe {
        let text = wide(message);
        let caption = wide("Herobora");
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn main() {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(null());

        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_LINK_CLASS,
        };
        let _ = InitCommonControlsEx(&controls);

        // Один экземпляр: повторный запуск открывает настройки уже работающей программы.
        let mutex_name = wide(MUTEX_NAME);
        let mutex = CreateMutexW(null(), 0, mutex_name.as_ptr());
        if mutex.is_null() {
            show_fatal_error(&format!(
                "Не удалось запустить Herobora (код ошибки Windows: {}).",
                GetLastError()
            ));
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let class_name = wide(MAIN_CLASS);
            let existing = FindWindowW(class_name.as_ptr(), null());
            if !existing.is_null() {
                let mut process_id = 0u32;
                GetWindowThreadProcessId(existing, &mut process_id);
                AllowSetForegroundWindow(process_id);
                PostMessageW(existing, WM_APP_OPEN_SETTINGS, 0, 0);
            }
            CloseHandle(mutex);
            return;
        }

        let config_dir = config::config_dir();
        let config = config::load_config(&config_dir);

        // Поддерживаем запись в автозагрузке актуальной (например, если exe переместили).
        let startup_autostart_error = if config.autostart {
            autostart::set_autostart(true).err()
        } else {
            let _ = autostart::set_autostart(false);
            None
        };

        let small_width = GetSystemMetrics(SM_CXSMICON);
        let small_height = GetSystemMetrics(SM_CYSMICON);
        let big_width = GetSystemMetrics(SM_CXICON);
        let big_height = GetSystemMetrics(SM_CYICON);
        let tray_icon = load_icon(instance, small_width, small_height);
        let icon_small = load_icon(instance, small_width, small_height);
        let icon_big = load_icon(instance, big_width, big_height);

        // COM (STA) нужен для UI Automation, через который во многих приложениях
        // можно читать выделенный текст, вообще не трогая буфер обмена.
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let uia = Uia::new();
        debug_log(&format!("version: {}", version::full_version()));
        debug_log(&format!("uia: available={}", uia.is_some()));

        let mut state = Box::new(AppState {
            hwnd: null_mut(),
            instance,
            config,
            config_dir,
            tray_icon,
            uia,
            tray_added: false,
            hotkey_registered: false,
            modifier_hook: null_mut(),
            settings_hwnd: null_mut(),
            settings_open: false,
            exiting: false,
            taskbar_created_msg: 0,
        });
        let state_ptr: *mut AppState = &mut *state;

        let main_class_name = wide(MAIN_CLASS);
        let arrow = LoadCursorW(null_mut(), IDC_ARROW);
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon_big,
            hCursor: arrow,
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: main_class_name.as_ptr(),
            hIconSm: icon_small,
        };
        if RegisterClassExW(&window_class) == 0 {
            show_fatal_error("Не удалось зарегистрировать главное окно Herobora.");
            CloseHandle(mutex);
            return;
        }

        if !settings::register_classes(instance, icon_big, icon_small) {
            show_fatal_error("Не удалось зарегистрировать окно настроек Herobora.");
            CloseHandle(mutex);
            return;
        }

        let main_title = wide(MAIN_TITLE);
        let hwnd = CreateWindowExW(
            0,
            main_class_name.as_ptr(),
            main_title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            state_ptr as *const c_void,
        );
        if hwnd.is_null() {
            show_fatal_error("Не удалось создать главное окно Herobora.");
            CloseHandle(mutex);
            return;
        }

        (*state_ptr).hwnd = hwnd;
        let taskbar_message = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        (*state_ptr).taskbar_created_msg = taskbar_message;

        add_tray(&mut *state_ptr);

        if (*state_ptr).config.enabled {
            let registered = sync_hotkey(&mut *state_ptr, false);
            if !registered {
                let hotkey = (*state_ptr).config.hotkey();
                let message = format!(
                    "Не удалось зарегистрировать сочетание {}.\nВозможно, его уже использует другая программа. Откройте настройки и выберите другое сочетание.",
                    hotkey.display()
                );
                show_tray_balloon(&*state_ptr, "Herobora", &message);
            }
        }

        if let Some(error) = startup_autostart_error {
            show_tray_balloon(
                &*state_ptr,
                "Herobora",
                &format!("Не удалось настроить автозапуск: {error}"),
            );
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let settings_hwnd = (*state_ptr).settings_hwnd;
            let settings_message = !settings_hwnd.is_null()
                && (message.hwnd == settings_hwnd || IsChild(settings_hwnd, message.hwnd) != 0);

            // Esc в окне настроек = «Отмена»: закрыть без сохранения и без вопроса.
            // Исключения (отмена захвата в поле клавиши, закрытие списка) обрабатывает
            // сам элемент управления — тогда handle_escape возвращает false.
            if settings_message
                && (message.message == WM_KEYDOWN || message.message == WM_SYSKEYDOWN)
                && (message.wParam & 0xFFFF) as u16 == VK_ESCAPE
                && settings::handle_escape(settings_hwnd)
            {
                continue;
            }

            if settings_message && IsDialogMessageW(settings_hwnd, &message) != 0 {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        cleanup_runtime(&mut *state_ptr);
        drop(state);
        CloseHandle(mutex);
    }
}
