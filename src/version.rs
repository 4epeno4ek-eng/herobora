//! Версия программы.
//!
//! `VERSION` берётся из `Cargo.toml` (семантическая версия), а `BUILD_ID`
//! вычисляется в `build.rs` по содержимому исходников и ресурсов и меняется
//! автоматически при каждой корректировке кода.

/// Семантическая версия из `Cargo.toml`, например `1.1.0`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Короткий идентификатор сборки (8 hex-цифр), зависящий от содержимого исходников.
pub const BUILD_ID: &str = env!("HEROBORA_BUILD_ID");

/// Полная версия в формате SemVer build metadata: `1.1.0+3fa9c2d1`.
pub fn full_version() -> String {
    format!("{VERSION}+{BUILD_ID}")
}

/// Строка для интерфейса: `Herobora 1.1.0 · сборка 3fa9c2d1`.
pub fn display_version() -> String {
    format!("Herobora {VERSION} · сборка {BUILD_ID}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_strings_are_consistent() {
        assert!(!VERSION.is_empty());
        assert_eq!(BUILD_ID.len(), 8, "build id must be 8 hex digits");
        assert!(BUILD_ID.chars().all(|ch| ch.is_ascii_hexdigit()));

        assert_eq!(full_version(), format!("{VERSION}+{BUILD_ID}"));

        let display = display_version();
        assert!(display.contains(VERSION));
        assert!(display.contains(BUILD_ID));
        assert!(display.starts_with("Herobora "));
    }
}
