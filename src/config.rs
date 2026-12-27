use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_0, VK_9, VK_A, VK_BACK, VK_C, VK_DELETE, VK_DOWN, VK_END,
    VK_F1, VK_F11, VK_F4, VK_HOME, VK_INSERT, VK_LEFT, VK_NEXT, VK_PAUSE, VK_PRIOR, VK_Q,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP, VK_V, VK_X, VK_Z,
};

use crate::mapping::Direction;

pub const MOD_CTRL: u32 = MOD_CONTROL;
pub const MOD_ALT_KEY: u32 = MOD_ALT;
pub const MOD_SHIFT_KEY: u32 = MOD_SHIFT;
pub const ALLOWED_MODIFIERS: u32 = MOD_CTRL | MOD_ALT_KEY | MOD_SHIFT_KEY;

/// Горячая клавиша: набор модификаторов Win32 (MOD_*) + виртуальный код клавиши.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u16,
}

impl Hotkey {
    /// По умолчанию — Alt + Q (две клавиши).
    pub const DEFAULT: Hotkey = Hotkey {
        modifiers: MOD_ALT,
        vk: VK_Q,
    };

    pub fn new(modifiers: u32, vk: u16) -> Self {
        Hotkey { modifiers, vk }
    }

    /// Сочетание только из модификаторов, например Ctrl + Alt (vk == 0).
    pub fn is_modifier_only(&self) -> bool {
        self.vk == 0
    }

    /// Проверяет, что сочетание допустимо для регистрации в Herobora.
    pub fn validate(&self) -> Result<(), String> {
        if self.modifiers == 0 {
            return Err("Добавьте модификатор: Ctrl, Alt или Shift.".to_string());
        }
        if self.modifiers & !ALLOWED_MODIFIERS != 0 {
            return Err("Поддерживаются только модификаторы Ctrl, Alt и Shift.".to_string());
        }
        if self.is_modifier_only() {
            if self.modifiers.count_ones() < 2 {
                return Err(
                    "Для сочетания из одних модификаторов нужно минимум два: например, Ctrl + Alt."
                        .to_string(),
                );
            }
        } else if key_canonical(self.vk).is_none() {
            return Err("Эту клавишу нельзя использовать в сочетании.".to_string());
        }
        if let Some(reason) = reserved_combo_reason(self) {
            return Err(reason.to_string());
        }
        Ok(())
    }

    /// Текст для интерфейса, например «Alt + Q», «Ctrl + Shift + F5» или «Ctrl + Alt».
    pub fn display(&self) -> String {
        let mut parts = modifier_names(self.modifiers);
        if !self.is_modifier_only() {
            parts.push(key_label(self.vk).unwrap_or_else(|| "?".to_string()));
        }
        parts.join(" + ")
    }
}

/// Названия модификаторов в порядке отображения: Ctrl, Alt, Shift.
pub fn modifier_names(modifiers: u32) -> Vec<String> {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    if modifiers & MOD_CTRL != 0 {
        parts.push("Ctrl".to_string());
    }
    if modifiers & MOD_ALT != 0 {
        parts.push("Alt".to_string());
    }
    if modifiers & MOD_SHIFT != 0 {
        parts.push("Shift".to_string());
    }
    parts
}

/// Сочетания, которые нельзя перехватывать, чтобы не ломать управление Windows
/// и работу с буфером обмена.
pub fn reserved_combo_reason(hotkey: &Hotkey) -> Option<&'static str> {
    if hotkey.modifiers & MOD_ALT != 0 {
        match hotkey.vk {
            VK_F4 => return Some("Alt + F4 зарезервировано Windows."),
            VK_SPACE => return Some("Alt + Пробел зарезервировано Windows."),
            _ => {}
        }
    }

    // Стандартные сочетания копирования/вставки/вырезания нельзя делать
    // глобальной горячей клавишей: иначе они перестанут работать в других программах.
    let ctrl_only = hotkey.modifiers == MOD_CTRL;
    let shift_only = hotkey.modifiers == MOD_SHIFT;
    let ctrl_shift = hotkey.modifiers == (MOD_CTRL | MOD_SHIFT);

    if ctrl_only && matches!(hotkey.vk, VK_C | VK_V | VK_X | VK_INSERT) {
        return Some(
            "Ctrl+C, Ctrl+V, Ctrl+X и Ctrl+Insert — клавиши буфера обмена. Выберите другое сочетание.",
        );
    }
    if shift_only && matches!(hotkey.vk, VK_INSERT | VK_DELETE) {
        return Some(
            "Shift+Insert и Shift+Delete — клавиши буфера обмена. Выберите другое сочетание.",
        );
    }
    if ctrl_shift && matches!(hotkey.vk, VK_C | VK_V) {
        return Some(
            "Ctrl+Shift+C и Ctrl+Shift+V — стандартное копирование и вставка. Выберите другое сочетание.",
        );
    }
    None
}

/// Каноническое (английское) имя клавиши для хранения в config.json.
pub fn key_canonical(vk: u16) -> Option<String> {
    if (VK_A..=VK_Z).contains(&vk) {
        let letter = b'A' + (vk - VK_A) as u8;
        return Some((letter as char).to_string());
    }
    if (VK_0..=VK_9).contains(&vk) {
        let digit = b'0' + (vk - VK_0) as u8;
        return Some((digit as char).to_string());
    }
    if (VK_F1..=VK_F11).contains(&vk) {
        return Some(format!("F{}", vk - VK_F1 + 1));
    }
    let name = match vk {
        VK_SPACE => "Space",
        VK_RETURN => "Enter",
        VK_BACK => "Backspace",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PRIOR => "PageUp",
        VK_NEXT => "PageDown",
        VK_UP => "Up",
        VK_DOWN => "Down",
        VK_LEFT => "Left",
        VK_RIGHT => "Right",
        VK_PAUSE => "Pause",
        _ => return None,
    };
    Some(name.to_string())
}

/// Подпись клавиши для интерфейса на русском языке.
pub fn key_label(vk: u16) -> Option<String> {
    let label = match vk {
        VK_SPACE => "Пробел",
        VK_RETURN => "Enter",
        VK_BACK => "Backspace",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PRIOR => "Page Up",
        VK_NEXT => "Page Down",
        VK_UP => "↑",
        VK_DOWN => "↓",
        VK_LEFT => "←",
        VK_RIGHT => "→",
        VK_PAUSE => "Pause",
        _ => return key_canonical(vk),
    };
    Some(label.to_string())
}

/// Разбирает каноническое имя клавиши из config.json.
pub fn vk_from_name(name: &str) -> Option<u16> {
    let name = name.trim();
    if name.len() == 1 {
        let byte = name.as_bytes()[0].to_ascii_uppercase();
        if byte.is_ascii_uppercase() {
            return Some(VK_A + (byte - b'A') as u16);
        }
        if byte.is_ascii_digit() {
            return Some(VK_0 + (byte - b'0') as u16);
        }
        return None;
    }

    let lower = name.to_ascii_lowercase();
    if let Some(number) = lower.strip_prefix('f') {
        if let Ok(index) = number.parse::<u16>() {
            if (1..=11).contains(&index) {
                return Some(VK_F1 + index - 1);
            }
        }
        return None;
    }

    let vk = match lower.as_str() {
        "space" => VK_SPACE,
        "enter" | "return" => VK_RETURN,
        "backspace" => VK_BACK,
        "insert" => VK_INSERT,
        "delete" => VK_DELETE,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "prior" => VK_PRIOR,
        "pagedown" | "next" => VK_NEXT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "pause" => VK_PAUSE,
        _ => return None,
    };
    Some(vk)
}

/// Горячая клавиша в человекочитаемом виде для config.json.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyFile {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Имя обычной клавиши (`"Q"`, `"F5"`, ...) или `null` для сочетания
    /// только из модификаторов (например, Ctrl + Alt).
    pub key: Option<String>,
}

impl Default for HotkeyFile {
    fn default() -> Self {
        HotkeyFile {
            ctrl: false,
            alt: true,
            shift: false,
            key: Some("Q".to_string()),
        }
    }
}

impl HotkeyFile {
    pub fn from_hotkey(hotkey: Hotkey) -> Self {
        HotkeyFile {
            ctrl: hotkey.modifiers & MOD_CTRL != 0,
            alt: hotkey.modifiers & MOD_ALT != 0,
            shift: hotkey.modifiers & MOD_SHIFT != 0,
            key: if hotkey.is_modifier_only() {
                None
            } else {
                Some(key_canonical(hotkey.vk).unwrap_or_else(|| "Q".to_string()))
            },
        }
    }

    pub fn to_hotkey(&self) -> Option<Hotkey> {
        let mut modifiers = 0u32;
        if self.ctrl {
            modifiers |= MOD_CTRL;
        }
        if self.alt {
            modifiers |= MOD_ALT;
        }
        if self.shift {
            modifiers |= MOD_SHIFT;
        }
        let vk = match self.key.as_deref() {
            None => 0,
            Some(name) if name.trim().is_empty() => 0,
            Some(name) => vk_from_name(name)?,
        };
        let hotkey = Hotkey { modifiers, vk };
        hotkey.validate().ok()?;
        Some(hotkey)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Логический переключатель «Включить/выключить» из трея.
    pub enabled: bool,
    pub hotkey: HotkeyFile,
    pub direction: Direction,
    /// Запускать ли Herobora при входе пользователя в Windows.
    pub autostart: bool,
    /// Строгий режим: не использовать буфер обмена даже как резервный способ.
    /// В приложениях без прямого доступа к тексту перевод просто не выполняется.
    pub never_use_clipboard: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            hotkey: HotkeyFile::default(),
            direction: Direction::Auto,
            autostart: false,
            never_use_clipboard: false,
        }
    }
}

impl Config {
    /// Возвращает корректную горячую клавишу (или значение по умолчанию).
    pub fn hotkey(&self) -> Hotkey {
        self.hotkey.to_hotkey().unwrap_or(Hotkey::DEFAULT)
    }

    pub fn set_hotkey(&mut self, hotkey: Hotkey) {
        self.hotkey = HotkeyFile::from_hotkey(hotkey);
    }

    /// Приводит загруженные данные в безопасное состояние.
    pub fn sanitize(&mut self) {
        if self.hotkey.to_hotkey().is_none() {
            self.hotkey = HotkeyFile::default();
        }
    }
}

/// Папка с настройками. HEROBORA_CONFIG_DIR позволяет хранить их отдельно
/// (удобно для portable-режима и автотестов).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = env::var_os("HEROBORA_CONFIG_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Herobora");
        }
    }
    env::temp_dir().join("Herobora")
}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub fn load_config(dir: &Path) -> Config {
    let path = config_path(dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Config::default();
    };
    match serde_json::from_str::<Config>(&raw) {
        Ok(mut config) => {
            config.sanitize();
            config
        }
        Err(_) => Config::default(),
    }
}

pub fn save_config(dir: &Path, config: &Config) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| {
        format!(
            "не удалось создать папку настроек «{}»: {error}",
            dir.display()
        )
    })?;

    let mut json = serde_json::to_string_pretty(config)
        .map_err(|error| format!("не удалось сериализовать настройки: {error}"))?;
    json.push('\n');

    let path = config_path(dir);
    let temp = dir.join("config.json.tmp");
    fs::write(&temp, json.as_bytes())
        .map_err(|error| format!("не удалось записать файл настроек: {error}"))?;

    if fs::rename(&temp, &path).is_err() {
        let _ = fs::remove_file(&path);
        fs::rename(&temp, &path)
            .map_err(|error| format!("не удалось сохранить файл настроек: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_F5, VK_TAB};

    static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let counter = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let mut dir = env::temp_dir();
        dir.push(format!(
            "herobora_test_{tag}_{}_{}_{}",
            std::process::id(),
            nanos,
            counter
        ));
        dir
    }

    #[test]
    fn default_is_alt_q_and_enabled() {
        let config = Config::default();
        assert!(config.enabled);
        assert_eq!(config.hotkey(), Hotkey::DEFAULT);
        assert_eq!(config.hotkey().display(), "Alt + Q");
        assert_eq!(config.direction, Direction::Auto);
        assert!(!config.autostart);
    }

    #[test]
    fn default_json_is_readable() {
        let value = serde_json::to_value(Config::default()).unwrap();
        assert_eq!(value["enabled"], true);
        assert_eq!(value["hotkey"]["alt"], true);
        assert_eq!(value["hotkey"]["ctrl"], false);
        assert_eq!(value["hotkey"]["shift"], false);
        assert_eq!(value["hotkey"]["key"], "Q");
        assert_eq!(value["direction"], "auto");
        assert_eq!(value["autostart"], false);
        assert_eq!(value["never_use_clipboard"], false);
    }

    #[test]
    fn every_supported_key_roundtrips_through_name() {
        let mut keys: Vec<u16> = Vec::new();
        keys.extend(VK_A..=VK_Z);
        keys.extend(VK_0..=VK_9);
        keys.extend(VK_F1..=VK_F11);
        keys.extend([
            VK_SPACE, VK_RETURN, VK_BACK, VK_INSERT, VK_DELETE, VK_HOME, VK_END, VK_PRIOR, VK_NEXT,
            VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_PAUSE,
        ]);
        for vk in keys {
            let name = key_canonical(vk).expect("key should be supported");
            assert_eq!(vk_from_name(&name), Some(vk), "name = {name}");
            assert!(key_label(vk).is_some());
        }
        assert_eq!(vk_from_name("f12"), None);
        assert_eq!(vk_from_name("q"), Some(VK_Q));
    }

    #[test]
    fn hotkey_validation() {
        assert!(Hotkey::new(MOD_ALT, VK_Q).validate().is_ok());
        assert!(Hotkey::new(MOD_CTRL | MOD_ALT | MOD_SHIFT, VK_F5)
            .validate()
            .is_ok());
        assert!(Hotkey::new(0, VK_Q).validate().is_err());
        assert!(Hotkey::new(MOD_ALT, VK_TAB).validate().is_err());
        assert!(Hotkey::new(MOD_ALT, VK_F4).validate().is_err());
        assert!(Hotkey::new(MOD_ALT, VK_SPACE).validate().is_err());
        assert!(Hotkey::new(MOD_ALT, 0x7B).validate().is_err()); // F12

        // Сочетания только из модификаторов: минимум два модификатора.
        assert!(Hotkey::new(MOD_CTRL | MOD_ALT, 0).validate().is_ok());
        assert!(Hotkey::new(MOD_ALT | MOD_SHIFT, 0).validate().is_ok());
        assert!(Hotkey::new(MOD_CTRL | MOD_SHIFT, 0).validate().is_ok());
        assert!(Hotkey::new(MOD_CTRL | MOD_ALT | MOD_SHIFT, 0)
            .validate()
            .is_ok());
        assert!(Hotkey::new(MOD_CTRL, 0).validate().is_err());
        assert!(Hotkey::new(MOD_ALT, 0).validate().is_err());
        assert!(Hotkey::new(MOD_SHIFT, 0).validate().is_err());
        assert!(Hotkey::new(0, 0).validate().is_err());
    }

    #[test]
    fn modifier_only_hotkeys_display_and_roundtrip() {
        let ctrl_alt = Hotkey::new(MOD_CTRL | MOD_ALT, 0);
        assert!(ctrl_alt.is_modifier_only());
        assert_eq!(ctrl_alt.display(), "Ctrl + Alt");

        let file = HotkeyFile::from_hotkey(ctrl_alt);
        assert_eq!(file.key, None);
        assert_eq!(file.to_hotkey(), Some(ctrl_alt));

        let json = serde_json::to_string(&file).unwrap();
        assert!(json.contains("\"key\":null"));
        let parsed: HotkeyFile =
            serde_json::from_str(r#"{"ctrl":true,"alt":true,"shift":false,"key":null}"#).unwrap();
        assert_eq!(parsed.to_hotkey(), Some(ctrl_alt));

        // Один модификатор без обычной клавиши недопустим.
        let single: HotkeyFile =
            serde_json::from_str(r#"{"ctrl":true,"alt":false,"shift":false,"key":null}"#).unwrap();
        assert_eq!(single.to_hotkey(), None);

        let alt_shift = Hotkey::new(MOD_ALT | MOD_SHIFT, 0);
        assert_eq!(alt_shift.display(), "Alt + Shift");
        assert_eq!(
            HotkeyFile::from_hotkey(alt_shift).to_hotkey(),
            Some(alt_shift)
        );
    }

    #[test]
    fn clipboard_shortcuts_cannot_be_global_hotkeys() {
        // Эти сочетания должны оставаться доступными для буфера обмена.
        for hotkey in [
            Hotkey::new(MOD_CTRL, VK_C),
            Hotkey::new(MOD_CTRL, VK_V),
            Hotkey::new(MOD_CTRL, VK_X),
            Hotkey::new(MOD_CTRL, VK_INSERT),
            Hotkey::new(MOD_SHIFT, VK_INSERT),
            Hotkey::new(MOD_SHIFT, VK_DELETE),
            Hotkey::new(MOD_CTRL | MOD_SHIFT, VK_C),
            Hotkey::new(MOD_CTRL | MOD_SHIFT, VK_V),
        ] {
            assert!(
                hotkey.validate().is_err(),
                "{} must not be allowed as a global hotkey",
                hotkey.display()
            );
        }

        // Обычные пользовательские комбинации при этом разрешены.
        for hotkey in [
            Hotkey::new(MOD_CTRL, VK_Q),
            Hotkey::new(MOD_CTRL | MOD_ALT, VK_C),
            Hotkey::new(MOD_ALT, VK_C),
            Hotkey::new(MOD_CTRL | MOD_SHIFT, VK_F5),
            Hotkey::new(MOD_CTRL | MOD_ALT | MOD_SHIFT, VK_C),
        ] {
            assert!(
                hotkey.validate().is_ok(),
                "{} should be allowed",
                hotkey.display()
            );
        }
    }

    #[test]
    fn hotkey_display_and_file_roundtrip() {
        let hotkey = Hotkey::new(MOD_CTRL | MOD_SHIFT | MOD_ALT, VK_F5);
        assert_eq!(hotkey.display(), "Ctrl + Alt + Shift + F5");
        let file = HotkeyFile::from_hotkey(hotkey);
        assert_eq!(file.to_hotkey(), Some(hotkey));

        let space = Hotkey::new(MOD_CTRL, VK_SPACE);
        assert_eq!(space.display(), "Ctrl + Пробел");
        assert_eq!(HotkeyFile::from_hotkey(space).to_hotkey(), Some(space));
    }

    #[test]
    fn invalid_hotkey_file_falls_back_to_default() {
        let mut config = Config {
            hotkey: HotkeyFile {
                ctrl: false,
                alt: false,
                shift: false,
                key: Some("Q".into()),
            },
            ..Config::default()
        };
        assert_eq!(config.hotkey(), Hotkey::DEFAULT);
        config.sanitize();
        assert_eq!(config.hotkey, HotkeyFile::default());
    }

    #[test]
    fn save_load_and_corrupt_file() {
        let dir = temp_dir("config");
        let config = Config {
            enabled: false,
            direction: Direction::RuToEn,
            autostart: true,
            never_use_clipboard: true,
            hotkey: HotkeyFile::from_hotkey(Hotkey::new(MOD_CTRL | MOD_SHIFT, VK_SPACE)),
        };

        save_config(&dir, &config).unwrap();
        let loaded = load_config(&dir);
        assert_eq!(loaded, config);
        let raw = fs::read_to_string(config_path(&dir)).unwrap();
        assert!(raw.contains("\"direction\": \"ru_to_en\""));
        assert!(raw.contains("\"key\": \"Space\""));
        assert!(raw.contains("\"never_use_clipboard\": true"));

        fs::write(config_path(&dir), "{ broken json").unwrap();
        assert_eq!(load_config(&dir), Config::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_and_partial_json_use_defaults() {
        let dir = temp_dir("missing");
        assert_eq!(load_config(&dir), Config::default());

        fs::create_dir_all(&dir).unwrap();
        fs::write(config_path(&dir), r#"{"enabled": false}"#).unwrap();
        let loaded = load_config(&dir);
        assert!(!loaded.enabled);
        assert_eq!(loaded.hotkey(), Hotkey::DEFAULT);
        assert_eq!(loaded.direction, Direction::Auto);
        assert!(!loaded.never_use_clipboard);

        let _ = fs::remove_dir_all(&dir);
    }
}
