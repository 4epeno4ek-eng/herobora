/// Преобразует строку Rust в UTF-16 с завершающим нулём для Win32 API.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Копирует строку в фиксированный UTF-16 буфер Win32, обрезая по границе
/// символа и гарантируя завершающий ноль.
pub fn copy_to_fixed(dest: &mut [u16], text: &str) {
    if dest.is_empty() {
        return;
    }
    let mut written = 0usize;
    let limit = dest.len() - 1;
    for ch in text.chars() {
        let mut units = [0u16; 2];
        let encoded = ch.encode_utf16(&mut units);
        if written + encoded.len() > limit {
            break;
        }
        dest[written..written + encoded.len()].copy_from_slice(encoded);
        written += encoded.len();
    }
    for unit in &mut dest[written..] {
        *unit = 0;
    }
}

pub const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    red as u32 | ((green as u32) << 8) | ((blue as u32) << 16)
}

pub fn win32_error(action: &str, code: u32) -> String {
    format!("Не удалось {action} (код ошибки Windows: {code}).")
}

/// Диагностический журнал: пишется только если задана переменная окружения
/// HEROBORA_DEBUG_LOG (путь к файлу). В обычной работе ничего не делает.
pub fn debug_log(message: &str) {
    let Some(path) = std::env::var_os("HEROBORA_DEBUG_LOG") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_is_nul_terminated() {
        let value = wide("Привет");
        assert_eq!(value.last(), Some(&0));
        assert_eq!(
            String::from_utf16_lossy(&value[..value.len() - 1]),
            "Привет"
        );
    }

    #[test]
    fn copy_to_fixed_truncates_safely() {
        let mut buffer = [1u16; 6];
        copy_to_fixed(&mut buffer, "абвгд");
        assert_eq!(buffer[5], 0);
        let text = String::from_utf16_lossy(&buffer[..5]);
        assert_eq!(text, "абвгд");

        let mut small = [7u16; 4];
        copy_to_fixed(&mut small, "😀😀😀");
        // Влез только один эмодзи (2 UTF-16 единицы), остаток буфера обнулён.
        assert_eq!(&small[2..], &[0, 0]);
        let text = String::from_utf16_lossy(&small[..2]);
        assert_eq!(text, "😀");
    }
}
