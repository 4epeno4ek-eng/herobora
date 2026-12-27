use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, GetStockObject, GetSysColorBrush, InvalidateRect, MonitorFromPoint,
    SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_3DFACE,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT, WHITE_BRUSH,
};
use windows_sys::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED, NMHDR, NM_CLICK, NM_RETURN};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU,
    VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetNextDlgTabItem,
    GetParent, GetWindowLongPtrW, LoadCursorW, MessageBoxW, PostMessageW, RegisterClassExW,
    SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow,
    SystemParametersInfoW, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON,
    BS_GROUPBOX, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CB_ADDSTRING, CB_GETCURSEL,
    CB_SETCURSEL, CS_HREDRAW, CS_VREDRAW, DLGC_WANTALLKEYS, DLGC_WANTARROWS, DLGC_WANTCHARS,
    GWLP_USERDATA, HICON, IDC_ARROW, IDC_HAND, IDNO, IDYES, MB_ICONWARNING, MB_OK, MB_YESNOCANCEL,
    SPI_GETWORKAREA, SW_SHOW, SW_SHOWNORMAL, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_SETFOCUS, WM_SETFONT,
    WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_APPWINDOW, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::config::{
    modifier_names, Config, Hotkey, MOD_ALT_KEY as MOD_ALT, MOD_CTRL, MOD_SHIFT_KEY as MOD_SHIFT,
};
use crate::input::pressed_modifiers;
use crate::mapping::Direction;
use crate::version;
use crate::winutil::{rgb, wide};

const SETTINGS_CLASS: &str = "Herobora.Settings";
const HOTKEY_CLASS: &str = "Herobora.HotkeyBox";

const ID_HOTKEY: usize = 101;
const ID_RESET: usize = 102;
const ID_DIRECTION: usize = 103;
const ID_AUTOSTART: usize = 104;
const ID_CLIPBOARD: usize = 105;
const ID_SAVE: usize = 106;
const ID_CANCEL: usize = 107;
const ID_GITHUB_LINK: usize = 108;

const GITHUB_URL: &str = env!("CARGO_PKG_REPOSITORY");
const GITHUB_LINK_TEXT: &str = "GitHub: 4epeno4ek-eng/herobora";

const CLIENT_WIDTH: f32 = 488.0;
const CLIENT_HEIGHT: f32 = 528.0;

const HINT_DEFAULT: &str = "Нажмите в поле и введите своё сочетание, например Alt + Q или Ctrl + Alt. Ctrl+C и Ctrl+V не перехватываются.";
const HINT_DIRECTION: &str = "В режиме «Авто» направление определяется по буквам в тексте.";
const HINT_AUTOSTART: &str = "Добавляет Herobora в автозагрузку при входе в Windows.";
const HINT_CLIPBOARD: &str =
    "Строгий режим: в неподдерживаемых приложениях перевод не сработает, буфер останется нетронутым.";

const COLOR_MUTED: u32 = rgb(82, 88, 100);
const COLOR_ERROR: u32 = rgb(190, 32, 38);
const COLOR_ACCENT: u32 = rgb(47, 99, 235);

/// Значения, которые диалог настроек передаёт в основное приложение.
pub struct SettingsValues {
    pub hotkey: Hotkey,
    pub direction: Direction,
    pub autostart: bool,
    pub never_use_clipboard: bool,
}

struct Fonts {
    header: HFONT,
    body: HFONT,
    small: HFONT,
    hotkey: HFONT,
}

struct SettingsState {
    owner: HWND,
    instance: HINSTANCE,
    hwnd: HWND,
    dpi: u32,
    scale: f32,
    fonts: Fonts,
    subtitle: HWND,
    hint_hwnd: HWND,
    hint_direction: HWND,
    hint_autostart: HWND,
    hint_clipboard: HWND,
    version_hwnd: HWND,
    github_link_hwnd: HWND,
    direction_hwnd: HWND,
    autostart_hwnd: HWND,
    clipboard_hwnd: HWND,
    hotkey_hwnd: HWND,
    current_hotkey: Hotkey,
    initial_config: Config,
    focused: bool,
    capturing: bool,
    captured_modifiers: u32,
    /// В текущей попытке захвата ещё не нажимали обычную (не модификатор) клавишу.
    /// Нужно, чтобы принять сочетание вроде Ctrl + Alt по отпусканию модификаторов.
    modifier_only_clean: bool,
    error: Option<String>,
}

impl SettingsState {
    fn new(owner: HWND, instance: HINSTANCE, config: &Config) -> Self {
        let dpi = unsafe { GetDpiForSystem() };
        let dpi = if dpi == 0 { 96 } else { dpi };
        SettingsState {
            owner,
            instance,
            hwnd: null_mut(),
            dpi,
            scale: dpi as f32 / 96.0,
            fonts: Fonts {
                header: null_mut(),
                body: null_mut(),
                small: null_mut(),
                hotkey: null_mut(),
            },
            subtitle: null_mut(),
            hint_hwnd: null_mut(),
            hint_direction: null_mut(),
            hint_autostart: null_mut(),
            hint_clipboard: null_mut(),
            version_hwnd: null_mut(),
            github_link_hwnd: null_mut(),
            direction_hwnd: null_mut(),
            autostart_hwnd: null_mut(),
            clipboard_hwnd: null_mut(),
            hotkey_hwnd: null_mut(),
            current_hotkey: config.hotkey(),
            initial_config: config.clone(),
            focused: false,
            capturing: false,
            captured_modifiers: 0,
            modifier_only_clean: false,
            error: None,
        }
    }

    fn px(&self, value: f32) -> i32 {
        (value * self.scale).round() as i32
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn create_control(
        &self,
        class_name: &str,
        text: &str,
        style: u32,
        id: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        font: HFONT,
    ) -> HWND {
        let class_wide = wide(class_name);
        let text_wide = wide(text);
        let hwnd = CreateWindowExW(
            0,
            class_wide.as_ptr(),
            text_wide.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            self.hwnd,
            id as *mut c_void,
            self.instance,
            null(),
        );
        if !hwnd.is_null() && !font.is_null() {
            SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
        }
        hwnd
    }
}

unsafe fn create_font(pixel_height: i32, weight: u32) -> HFONT {
    let face = wide("Segoe UI");
    CreateFontW(
        -pixel_height.max(1),
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        face.as_ptr(),
    )
}

/// Регистрирует классы окна настроек и поля ввода горячей клавиши.
pub fn register_classes(instance: HINSTANCE, icon_big: HICON, icon_small: HICON) -> bool {
    unsafe {
        let cursor_arrow = LoadCursorW(null_mut(), IDC_ARROW);
        let cursor_hand = LoadCursorW(null_mut(), IDC_HAND);

        let settings_name = wide(SETTINGS_CLASS);
        let settings_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon_big,
            hCursor: cursor_arrow,
            hbrBackground: GetSysColorBrush(COLOR_3DFACE),
            lpszMenuName: null(),
            lpszClassName: settings_name.as_ptr(),
            hIconSm: icon_small,
        };
        let settings_ok =
            RegisterClassExW(&settings_class) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS;

        let hotkey_name = wide(HOTKEY_CLASS);
        let hotkey_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(hotkey_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: cursor_hand,
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: hotkey_name.as_ptr(),
            hIconSm: null_mut(),
        };
        let hotkey_ok =
            RegisterClassExW(&hotkey_class) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS;

        settings_ok && hotkey_ok
    }
}

/// Создаёт и показывает окно настроек. Пока оно открыто, основное приложение
/// не держит глобальную горячую клавишу зарегистрированной.
pub fn open_settings(owner: HWND, instance: HINSTANCE, config: &Config) -> Option<HWND> {
    let state_ptr = Box::into_raw(Box::new(SettingsState::new(owner, instance, config)));

    unsafe {
        let (dpi, scale) = ((*state_ptr).dpi, (*state_ptr).scale);
        let s = |value: f32| -> i32 { (value * scale).round() as i32 };

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let ex_style = WS_EX_APPWINDOW;
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: s(CLIENT_WIDTH),
            bottom: s(CLIENT_HEIGHT),
        };
        AdjustWindowRectExForDpi(&mut frame, style, 0, ex_style, dpi);
        let width = frame.right - frame.left;
        let height = frame.bottom - frame.top;

        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut monitor_info: MONITORINFO = std::mem::zeroed();
        monitor_info.cbSize = size_of::<MONITORINFO>() as u32;
        let mut work = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 800,
        };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut monitor_info) == 0 {
            let _ =
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
        } else {
            work = monitor_info.rcWork;
        }
        let x = work.left + ((work.right - work.left - width).max(0) / 2);
        let y = work.top + ((work.bottom - work.top - height).max(0) / 2);

        let class_wide = wide(SETTINGS_CLASS);
        let title_wide = wide("Herobora — Настройки");
        let hwnd = CreateWindowExW(
            ex_style,
            class_wide.as_ptr(),
            title_wide.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            state_ptr as *const c_void,
        );
        if hwnd.is_null() {
            // Если CreateWindowExW не удался, WM_NCDESTROY мог не прийти.
            // Небольшая утечка в аварийной ситуации безопаснее двойного free.
            return None;
        }

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let state = &*state_ptr;
        if !state.hotkey_hwnd.is_null() {
            SetFocus(state.hotkey_hwnd);
        }
        Some(hwnd)
    }
}

unsafe fn init_controls(state: &mut SettingsState, config: &Config) {
    let scale = state.scale;
    let s = move |value: f32| -> i32 { (value * scale).round() as i32 };

    state.fonts.header = create_font(s(23.0), FW_BOLD);
    state.fonts.body = create_font(s(14.0), FW_NORMAL);
    state.fonts.small = create_font(s(13.0), FW_NORMAL);
    state.fonts.hotkey = create_font(s(16.0), FW_SEMIBOLD);

    let group_style = WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32;
    let static_style = WS_CHILD | WS_VISIBLE;

    // Фон и подписи создаём первыми, чтобы они оказались ниже интерактивных элементов.
    let _header = state.create_control(
        "STATIC",
        "Перевод текста между раскладками",
        static_style,
        0,
        s(24.0),
        s(14.0),
        s(440.0),
        s(32.0),
        state.fonts.header,
    );
    state.subtitle = state.create_control(
        "STATIC",
        "Выделите текст и нажмите свою горячую клавишу — Herobora заменит его текстом в другой раскладке.",
        static_style,
        0,
        s(24.0),
        s(50.0),
        s(440.0),
        s(38.0),
        state.fonts.body,
    );

    let _group_hotkey = state.create_control(
        "BUTTON",
        "Горячая клавиша",
        group_style,
        0,
        s(24.0),
        s(98.0),
        s(440.0),
        s(134.0),
        state.fonts.body,
    );
    let _group_direction = state.create_control(
        "BUTTON",
        "Направление перевода",
        group_style,
        0,
        s(24.0),
        s(242.0),
        s(440.0),
        s(96.0),
        state.fonts.body,
    );

    state.hint_hwnd = state.create_control(
        "STATIC",
        HINT_DEFAULT,
        static_style,
        0,
        s(40.0),
        s(168.0),
        s(408.0),
        s(46.0),
        state.fonts.small,
    );
    state.hint_direction = state.create_control(
        "STATIC",
        HINT_DIRECTION,
        static_style,
        0,
        s(40.0),
        s(302.0),
        s(408.0),
        s(20.0),
        state.fonts.small,
    );
    state.hint_autostart = state.create_control(
        "STATIC",
        HINT_AUTOSTART,
        static_style,
        0,
        s(44.0),
        s(374.0),
        s(420.0),
        s(20.0),
        state.fonts.small,
    );
    state.hint_clipboard = state.create_control(
        "STATIC",
        HINT_CLIPBOARD,
        static_style,
        0,
        s(44.0),
        s(428.0),
        s(420.0),
        s(36.0),
        state.fonts.small,
    );
    state.version_hwnd = state.create_control(
        "STATIC",
        &version::display_version(),
        static_style,
        0,
        s(24.0),
        s(470.0),
        s(214.0),
        s(18.0),
        state.fonts.small,
    );
    let link_markup = format!("<a href=\"{GITHUB_URL}\">{GITHUB_LINK_TEXT}</a>");
    state.github_link_hwnd = state.create_control(
        "SysLink",
        &link_markup,
        WS_CHILD | WS_VISIBLE,
        ID_GITHUB_LINK,
        s(24.0),
        s(488.0),
        s(214.0),
        s(20.0),
        state.fonts.small,
    );

    // Порядок создания интерактивных элементов задаёт порядок табуляции:
    // поле клавиши → «По умолчанию» → направление → автозапуск →
    // «Не использовать буфер обмена» → «Сохранить» → «Отмена».
    state.hotkey_hwnd = state.create_control(
        HOTKEY_CLASS,
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        ID_HOTKEY,
        s(40.0),
        s(124.0),
        s(272.0),
        s(36.0),
        state.fonts.hotkey,
    );
    if !state.hotkey_hwnd.is_null() {
        SetWindowLongPtrW(
            state.hotkey_hwnd,
            GWLP_USERDATA,
            state as *mut SettingsState as isize,
        );
    }

    let _reset = state.create_control(
        "BUTTON",
        "По умолчанию",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        ID_RESET,
        s(322.0),
        s(126.0),
        s(126.0),
        s(32.0),
        state.fonts.body,
    );

    state.direction_hwnd = state.create_control(
        "COMBOBOX",
        "",
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | CBS_DROPDOWNLIST as u32
            | CBS_HASSTRINGS as u32,
        ID_DIRECTION,
        s(40.0),
        s(266.0),
        s(408.0),
        s(220.0),
        state.fonts.body,
    );
    if !state.direction_hwnd.is_null() {
        for direction in Direction::ALL {
            let label = wide(direction.label_ru());
            SendMessageW(
                state.direction_hwnd,
                CB_ADDSTRING,
                0,
                label.as_ptr() as LPARAM,
            );
        }
        SendMessageW(
            state.direction_hwnd,
            CB_SETCURSEL,
            config.direction.index() as WPARAM,
            0,
        );
    }

    state.autostart_hwnd = state.create_control(
        "BUTTON",
        "Запускать Herobora при входе в Windows",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        ID_AUTOSTART,
        s(24.0),
        s(348.0),
        s(440.0),
        s(24.0),
        state.fonts.body,
    );
    if !state.autostart_hwnd.is_null() {
        let checked = if config.autostart {
            BST_CHECKED
        } else {
            BST_UNCHECKED
        };
        SendMessageW(state.autostart_hwnd, BM_SETCHECK, checked as WPARAM, 0);
    }

    state.clipboard_hwnd = state.create_control(
        "BUTTON",
        "Не использовать буфер обмена",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        ID_CLIPBOARD,
        s(24.0),
        s(402.0),
        s(440.0),
        s(24.0),
        state.fonts.body,
    );
    if !state.clipboard_hwnd.is_null() {
        let checked = if config.never_use_clipboard {
            BST_CHECKED
        } else {
            BST_UNCHECKED
        };
        SendMessageW(state.clipboard_hwnd, BM_SETCHECK, checked as WPARAM, 0);
    }

    let _save = state.create_control(
        "BUTTON",
        "Сохранить",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        ID_SAVE,
        s(352.0),
        s(478.0),
        s(112.0),
        s(32.0),
        state.fonts.body,
    );
    let _cancel = state.create_control(
        "BUTTON",
        "Отмена",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        ID_CANCEL,
        s(242.0),
        s(478.0),
        s(100.0),
        s(32.0),
        state.fonts.body,
    );
}

fn state_ptr(hwnd: HWND) -> *mut SettingsState {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState }
}

fn modifier_bit(vk: u16) -> Option<u32> {
    match vk {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Some(MOD_SHIFT),
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Some(MOD_CTRL),
        VK_MENU | VK_LMENU | VK_RMENU => Some(MOD_ALT),
        _ => None,
    }
}

fn invalidate_hotkey_box(state: &SettingsState) {
    if !state.hotkey_hwnd.is_null() {
        unsafe {
            InvalidateRect(state.hotkey_hwnd, null(), 0);
        }
    }
}

fn clear_error(state: &mut SettingsState) {
    if state.error.take().is_some() && !state.hint_hwnd.is_null() {
        let text = wide(HINT_DEFAULT);
        unsafe {
            SetWindowTextW(state.hint_hwnd, text.as_ptr());
            InvalidateRect(state.hint_hwnd, null(), 1);
        }
    }
}

fn show_error(state: &mut SettingsState, message: &str) {
    state.error = Some(message.to_string());
    if !state.hint_hwnd.is_null() {
        let text = wide(message);
        unsafe {
            SetWindowTextW(state.hint_hwnd, text.as_ptr());
            InvalidateRect(state.hint_hwnd, null(), 1);
        }
    }
}

fn begin_capture(state: &mut SettingsState) {
    state.focused = true;
    state.capturing = true;
    state.captured_modifiers = pressed_modifiers();
    state.modifier_only_clean = true;
    clear_error(state);
    invalidate_hotkey_box(state);
}

fn stop_capture(state: &mut SettingsState) {
    state.capturing = false;
    state.captured_modifiers = 0;
    state.modifier_only_clean = false;
    clear_error(state);
    invalidate_hotkey_box(state);
}

/// Принимает сочетание только из модификаторов (например, Ctrl + Alt),
/// когда пользователь отпускает одну из зажатых клавиш, не нажимая других.
fn finish_modifier_only(state: &mut SettingsState, before_release: u32) -> bool {
    if !state.capturing || !state.modifier_only_clean || before_release.count_ones() < 2 {
        return false;
    }
    let candidate = Hotkey::new(before_release, 0);
    match candidate.validate() {
        Ok(()) => {
            state.current_hotkey = candidate;
            state.capturing = false;
            state.captured_modifiers = 0;
            state.modifier_only_clean = false;
            clear_error(state);
            invalidate_hotkey_box(state);
            true
        }
        Err(message) => {
            show_error(state, &message);
            false
        }
    }
}

fn paint_hotkey_box(state: &SettingsState, hwnd: HWND) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut paint);
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);

        let white = CreateSolidBrush(rgb(255, 255, 255));
        FillRect(hdc, &rect, white);
        DeleteObject(white);

        let border_color = if state.capturing && state.error.is_some() {
            COLOR_ERROR
        } else if state.capturing || state.focused {
            COLOR_ACCENT
        } else {
            rgb(150, 156, 168)
        };
        let thickness = if state.capturing || state.focused {
            state.px(2.0).max(2)
        } else {
            1
        };
        let border = CreateSolidBrush(border_color);
        let top = RECT {
            left: 0,
            top: 0,
            right: rect.right,
            bottom: thickness,
        };
        let bottom = RECT {
            left: 0,
            top: rect.bottom - thickness,
            right: rect.right,
            bottom: rect.bottom,
        };
        let left = RECT {
            left: 0,
            top: thickness,
            right: thickness,
            bottom: rect.bottom - thickness,
        };
        let right = RECT {
            left: rect.right - thickness,
            top: thickness,
            right: rect.right,
            bottom: rect.bottom - thickness,
        };
        FillRect(hdc, &top, border);
        FillRect(hdc, &bottom, border);
        FillRect(hdc, &left, border);
        FillRect(hdc, &right, border);
        DeleteObject(border);

        let text = if state.capturing {
            if state.captured_modifiers == 0 {
                "Нажмите сочетание…".to_string()
            } else {
                let mut parts = modifier_names(state.captured_modifiers);
                parts.push("…".to_string());
                parts.join(" + ")
            }
        } else {
            state.current_hotkey.display()
        };

        let old_font = SelectObject(hdc, state.fonts.hotkey);
        SetBkMode(hdc, TRANSPARENT as i32);
        let text_color = if state.capturing && state.captured_modifiers == 0 {
            rgb(112, 118, 130)
        } else {
            rgb(24, 27, 36)
        };
        SetTextColor(hdc, text_color);

        let mut text_rect = RECT {
            left: rect.left + state.px(13.0),
            top: rect.top,
            right: rect.right - state.px(13.0),
            bottom: rect.bottom,
        };
        let text_wide = wide(&text);
        DrawTextW(
            hdc,
            text_wide.as_ptr(),
            -1,
            &mut text_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(hdc, old_font);
        EndPaint(hwnd, &paint);
    }
}

fn handle_hotkey_keydown(state: &mut SettingsState, hwnd: HWND, vk: u16) {
    // Модификаторы только накапливаем и показываем в поле.
    if let Some(bit) = modifier_bit(vk) {
        if !state.capturing {
            state.capturing = true;
            state.captured_modifiers = 0;
            state.modifier_only_clean = true;
        }
        // Начало новой попытки с нуля модификаторов — снова можно ввести
        // сочетание только из модификаторов (например, Ctrl + Alt).
        if state.captured_modifiers == 0 {
            state.modifier_only_clean = true;
        }
        state.captured_modifiers |= bit | pressed_modifiers();
        clear_error(state);
        invalidate_hotkey_box(state);
        return;
    }

    let modifiers = state.captured_modifiers | pressed_modifiers();

    // Tab / Shift+Tab — навигация по диалогу, а не горячая клавиша.
    if vk == VK_TAB {
        stop_capture(state);
        unsafe {
            let parent = GetParent(hwnd);
            let previous = if modifiers & MOD_SHIFT != 0 { 1 } else { 0 };
            let next = GetNextDlgTabItem(parent, hwnd, previous);
            if !next.is_null() {
                SetFocus(next);
            }
        }
        return;
    }

    if vk == VK_ESCAPE {
        if state.capturing {
            stop_capture(state);
        } else {
            unsafe {
                PostMessageW(GetParent(hwnd), WM_COMMAND, ID_CANCEL as WPARAM, 0);
            }
        }
        return;
    }

    // Enter без модификаторов завершает ввод и сохраняет настройки.
    if vk == VK_RETURN && modifiers == 0 {
        stop_capture(state);
        unsafe {
            PostMessageW(GetParent(hwnd), WM_COMMAND, ID_SAVE as WPARAM, 0);
        }
        return;
    }

    if !state.capturing {
        state.capturing = true;
        state.modifier_only_clean = true;
    }
    // Нажата обычная клавиша — по отпусканию модификаторов уже нельзя
    // принимать сочетание «только модификаторы» в этой попытке.
    state.modifier_only_clean = false;
    state.captured_modifiers = modifiers;

    let candidate = Hotkey::new(modifiers, vk);
    match candidate.validate() {
        Ok(()) => {
            state.current_hotkey = candidate;
            state.capturing = false;
            state.captured_modifiers = 0;
            state.modifier_only_clean = false;
            clear_error(state);
            invalidate_hotkey_box(state);
        }
        Err(message) => {
            show_error(state, &message);
            invalidate_hotkey_box(state);
        }
    }
}

unsafe extern "system" fn hotkey_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let pointer = state_ptr(hwnd);
    if pointer.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *pointer;

    match msg {
        WM_GETDLGCODE => (DLGC_WANTALLKEYS | DLGC_WANTARROWS | DLGC_WANTCHARS) as LRESULT,
        WM_SETFOCUS => {
            // При получении фокуса (открытие окна, Tab) показываем текущую
            // комбинацию. Захват ввода начнётся по клику или первой нажатой клавише.
            state.focused = true;
            state.capturing = false;
            state.captured_modifiers = 0;
            clear_error(state);
            invalidate_hotkey_box(state);
            0
        }
        WM_KILLFOCUS => {
            state.focused = false;
            stop_capture(state);
            0
        }
        WM_LBUTTONDOWN => {
            if GetFocus() != hwnd {
                SetFocus(hwnd);
                begin_capture(state);
            } else if !state.capturing {
                begin_capture(state);
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            handle_hotkey_keydown(state, hwnd, (wparam & 0xFFFF) as u16);
            0
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let vk = (wparam & 0xFFFF) as u16;
            if let Some(bit) = modifier_bit(vk) {
                let before = state.captured_modifiers;
                state.captured_modifiers &= !bit;
                // Если пользователь зажал два и более модификатора и отпустил
                // один из них, не нажимая других клавиш, — это сочетание
                // только из модификаторов (например, Ctrl + Alt).
                if finish_modifier_only(state, before) {
                    return 0;
                }
            }
            if state.capturing {
                invalidate_hotkey_box(state);
            }
            0
        }
        WM_CHAR | WM_SYSCHAR => 0,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_hotkey_box(state, hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn selected_direction(state: &SettingsState) -> Direction {
    let index = unsafe { SendMessageW(state.direction_hwnd, CB_GETCURSEL, 0, 0) };
    if index < 0 {
        Direction::Auto
    } else {
        Direction::from_index(index as usize)
    }
}

fn checkbox_checked(hwnd: HWND) -> bool {
    unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT }
}

/// Есть ли в окне настройки, ещё не применённые кнопкой «Сохранить».
fn has_unsaved_changes(state: &SettingsState) -> bool {
    let initial = &state.initial_config;
    state.current_hotkey != initial.hotkey()
        || selected_direction(state) != initial.direction
        || checkbox_checked(state.autostart_hwnd) != initial.autostart
        || checkbox_checked(state.clipboard_hwnd) != initial.never_use_clipboard
}

/// Обработка Esc на уровне цикла сообщений окна настроек.
/// Возвращает true, если Esc обработан как «Отмена» (окно закроется без сохранения).
/// Возвращает false, если Esc должен получить сам элемент управления: отмена
/// захвата в поле горячей клавиши или закрытие раскрытого списка направлений.
pub fn handle_escape(settings_hwnd: HWND) -> bool {
    const CB_GETDROPPEDSTATE: u32 = 0x0157;
    unsafe {
        let pointer = state_ptr(settings_hwnd);
        if !pointer.is_null() {
            let state = &*pointer;
            let focus = GetFocus();
            if state.capturing && focus == state.hotkey_hwnd {
                return false;
            }
            if focus == state.direction_hwnd
                && SendMessageW(state.direction_hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0
            {
                return false;
            }
        }
        PostMessageW(settings_hwnd, WM_COMMAND, ID_CANCEL as WPARAM, 0);
        true
    }
}

/// Открывает страницу проекта на GitHub в браузере по умолчанию.
unsafe fn open_github(owner: HWND) {
    let operation = wide("open");
    let url = wide(GITHUB_URL);
    let result = ShellExecuteW(
        owner,
        operation.as_ptr(),
        url.as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
    if (result as isize) <= 32 {
        let text = wide(&format!(
            "Не удалось открыть ссылку в браузере.\n\n{GITHUB_URL}"
        ));
        let caption = wide("Herobora — Настройки");
        MessageBoxW(
            owner,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// Закрытие окна настроек крестиком. Если есть несохранённые изменения,
/// спрашиваем, сохранить ли их; при отказе изменения теряются.
/// Кнопка «Отмена» и Esc сюда не ведут — они сразу закрывают окно без сохранения.
unsafe fn request_close(hwnd: HWND) {
    let pointer = state_ptr(hwnd);
    if pointer.is_null() {
        DestroyWindow(hwnd);
        return;
    }
    let state = &*pointer;
    if !has_unsaved_changes(state) {
        DestroyWindow(hwnd);
        return;
    }

    let text = wide(
        "Сохранить изменения перед закрытием?\n\nЕсли выбрать «Нет», изменения будут потеряны.",
    );
    let caption = wide("Herobora — Настройки");
    let choice = MessageBoxW(
        hwnd,
        text.as_ptr(),
        caption.as_ptr(),
        MB_YESNOCANCEL | MB_ICONWARNING,
    );
    match choice {
        IDYES => handle_save(hwnd),
        IDNO => {
            DestroyWindow(hwnd);
        }
        // «Отмена» или закрытие самого вопроса — остаёмся в настройках.
        _ => {}
    }
}

unsafe fn handle_save(hwnd: HWND) {
    let state = &mut *state_ptr(hwnd);

    let values = SettingsValues {
        hotkey: state.current_hotkey,
        direction: selected_direction(state),
        autostart: checkbox_checked(state.autostart_hwnd),
        never_use_clipboard: checkbox_checked(state.clipboard_hwnd),
    };

    match crate::apply_settings_from_dialog(state.owner, &values) {
        Ok(warnings) => {
            if !warnings.is_empty() {
                let text = wide(&warnings.join("\n\n"));
                let caption = wide("Herobora — Настройки");
                MessageBoxW(
                    hwnd,
                    text.as_ptr(),
                    caption.as_ptr(),
                    MB_OK | MB_ICONWARNING,
                );
            }
            DestroyWindow(hwnd);
        }
        Err(error) => {
            let text = wide(&format!("Не удалось применить настройки.\n\n{error}"));
            let caption = wide("Herobora — Настройки");
            MessageBoxW(
                hwnd,
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

unsafe fn delete_fonts(state: &SettingsState) {
    for font in [
        state.fonts.header,
        state.fonts.body,
        state.fonts.small,
        state.fonts.hotkey,
    ] {
        if !font.is_null() {
            DeleteObject(font);
        }
    }
}

unsafe extern "system" fn settings_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let create =
                &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let pointer = create.lpCreateParams as *mut SettingsState;
            if pointer.is_null() {
                return -1;
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer as isize);
            let state = &mut *pointer;
            state.hwnd = hwnd;
            let config = state.initial_config.clone();
            init_controls(state, &config);
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let notification = ((wparam >> 16) & 0xFFFF) as u32;
            let pointer = state_ptr(hwnd);
            if pointer.is_null() {
                return 0;
            }
            let state = &mut *pointer;
            if notification == 0 {
                // BN_CLICKED == 0
                match id {
                    ID_SAVE => {
                        handle_save(hwnd);
                        return 0;
                    }
                    ID_CANCEL => {
                        // «Отмена» и Esc — отказ от изменений и немедленное закрытие.
                        DestroyWindow(hwnd);
                        return 0;
                    }
                    ID_RESET => {
                        state.current_hotkey = Hotkey::DEFAULT;
                        stop_capture(state);
                        return 0;
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let pointer = state_ptr(hwnd);
            if pointer.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let state = &*pointer;
            let hdc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
            let control = lparam as HWND;
            SetBkMode(hdc, TRANSPARENT as i32);
            if control == state.hint_hwnd && state.error.is_some() {
                SetTextColor(hdc, COLOR_ERROR);
            } else if control == state.subtitle
                || control == state.hint_hwnd
                || control == state.hint_direction
                || control == state.hint_autostart
                || control == state.hint_clipboard
                || control == state.version_hwnd
            {
                SetTextColor(hdc, COLOR_MUTED);
            }
            // Внутри тематических GroupBox фон белый, снаружи — системный COLOR_3DFACE.
            if control == state.hint_hwnd || control == state.hint_direction {
                GetStockObject(WHITE_BRUSH) as LRESULT
            } else {
                GetSysColorBrush(COLOR_3DFACE) as LRESULT
            }
        }
        WM_DESTROY => {
            let pointer = state_ptr(hwnd);
            if !pointer.is_null() {
                let state = &*pointer;
                if !state.owner.is_null() {
                    PostMessageW(state.owner, crate::WM_APP_SETTINGS_CLOSED, 0, 0);
                }
            }
            0
        }
        WM_NOTIFY => {
            let pointer = state_ptr(hwnd);
            if !pointer.is_null() && lparam != 0 {
                let state = &*pointer;
                let header = &*(lparam as *const NMHDR);
                if header.hwndFrom == state.github_link_hwnd
                    && (header.code == NM_CLICK || header.code == NM_RETURN)
                {
                    open_github(hwnd);
                }
            }
            0
        }
        WM_CLOSE => {
            // Крестик в заголовке: при несохранённых изменениях сначала спросим.
            request_close(hwnd);
            0
        }
        WM_NCDESTROY => {
            let pointer = state_ptr(hwnd);
            let result = DefWindowProcW(hwnd, msg, wparam, lparam);
            if !pointer.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(pointer);
                delete_fonts(&state);
                drop(state);
            }
            result
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
