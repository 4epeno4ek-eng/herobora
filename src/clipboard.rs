use std::ptr::{copy_nonoverlapping, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::{CF_BITMAP, CF_UNICODETEXT};
use windows_sys::Win32::UI::WindowsAndMessaging::{CopyImage, IMAGE_BITMAP};

use crate::winutil::wide;

// Буфер обмена может содержать большие изображения (например, DIB от 4K-скриншота
// занимает ~33 МБ). Ограничения достаточны для обычных картинок и защищают
// от неконтролируемого расхода памяти на гигантских/повреждённых данных.
const MAX_SINGLE_FORMAT_BYTES: usize = 256 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 512 * 1024 * 1024;
const CLIPBOARD_OPEN_ATTEMPTS: u32 = 30;
const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(10);

/// Снимок содержимого буфера обмена, чтобы вернуть его после перевода.
/// Поддерживает текстовые и большинство стандартных форматов (DIB/DIBV5, PNG,
/// RTF, HTML, список файлов и т. п.), а также CF_BITMAP.
#[derive(Debug, Default)]
pub struct ClipboardSnapshot {
    formats: Vec<SavedFormat>,
    /// Копии HBITMAP, которыми владеет снимок. При восстановлении передаются
    /// буферу обмена; неиспользованные освобождаются в `Drop`.
    bitmaps: Vec<HBITMAP>,
}

impl ClipboardSnapshot {
    /// Количество форматов, сохранённых как участки памяти (для диагностики).
    pub fn memory_format_count(&self) -> usize {
        self.formats.len()
    }

    /// Количество сохранённых растровых изображений CF_BITMAP (для диагностики).
    pub fn bitmap_count(&self) -> usize {
        self.bitmaps.len()
    }
}

impl Drop for ClipboardSnapshot {
    fn drop(&mut self) {
        for bitmap in self.bitmaps.drain(..) {
            if !bitmap.is_null() {
                unsafe {
                    DeleteObject(bitmap);
                }
            }
        }
    }
}

#[derive(Debug)]
struct SavedFormat {
    format: u32,
    registered_name: Option<String>,
    bytes: Vec<u8>,
}

/// Форматы, которые нельзя безопасно скопировать как HGLOBAL (GDI-объекты,
/// приватные форматы приложений). CF_BITMAP обрабатывается отдельно через
/// CopyImage; метафайлы и палитры встречаются редко и не снимаются.
fn can_snapshot_as_memory(format: u32) -> bool {
    if matches!(format, 2 | 3 | 9 | 14 | 0x0080 | 0x0082 | 0x0083 | 0x008E) {
        return false;
    }
    // CF_PRIVATEFIRST..CF_PRIVATELAST и CF_GDIOBJFIRST..CF_GDIOBJLAST
    !(0x0200..=0x03FF).contains(&format)
}

fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn open_clipboard(_owner: HWND) -> bool {
    // Буфер открывается без окна-владельца. После EmptyClipboard владельцем
    // становится NULL, поэтому другие приложения при копировании не шлют
    // нашему UI-потоку WM_DESTROYCLIPBOARD и не ждут его обработки, пока мы
    // ждём изменения буфера после Ctrl+C.
    for attempt in 0..CLIPBOARD_OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return true;
        }
        if attempt + 1 < CLIPBOARD_OPEN_ATTEMPTS {
            thread::sleep(CLIPBOARD_RETRY_DELAY);
        }
    }
    false
}

/// Текущий номер последовательности буфера обмена: меняется при каждом изменении.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Ждёт, пока буфер обмена изменится после предыдущего снимка номера.
pub fn wait_for_change(previous: u32, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        if sequence() != previous {
            return true;
        }
        if started.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(8));
    }
}

fn format_name(format: u32) -> Option<String> {
    let mut buffer = [0u16; 256];
    let length =
        unsafe { GetClipboardFormatNameW(format, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return None;
    }
    let length = (length as usize).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Снимает копию буфера обмена. `None` означает, что буфер занят другим
/// приложением и снимок сделать не удалось.
pub fn snapshot(owner: HWND) -> Option<ClipboardSnapshot> {
    if !open_clipboard(owner) {
        return None;
    }

    let mut snapshot = ClipboardSnapshot::default();
    let mut total = 0usize;
    let mut format = 0u32;

    unsafe {
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }

            // CF_BITMAP — не HGLOBAL, а GDI-объект: делаем собственную копию.
            if format == CF_BITMAP as u32 {
                let handle = GetClipboardData(format);
                if !handle.is_null() {
                    let copy = CopyImage(handle, IMAGE_BITMAP, 0, 0, 0);
                    if !copy.is_null() {
                        snapshot.bitmaps.push(copy as HBITMAP);
                    }
                }
                continue;
            }

            if !can_snapshot_as_memory(format) {
                continue;
            }

            let handle = GetClipboardData(format);
            if handle.is_null() {
                continue;
            }
            let size = GlobalSize(handle);
            if size == 0
                || size > MAX_SINGLE_FORMAT_BYTES
                || total.saturating_add(size) > MAX_TOTAL_BYTES
            {
                continue;
            }
            let pointer = GlobalLock(handle) as *const u8;
            if pointer.is_null() {
                continue;
            }
            let bytes = std::slice::from_raw_parts(pointer, size).to_vec();
            GlobalUnlock(handle);

            let registered_name = if format >= 0xC000 {
                format_name(format)
            } else {
                None
            };
            total += bytes.len();
            snapshot.formats.push(SavedFormat {
                format,
                registered_name,
                bytes,
            });
        }
        CloseClipboard();
    }

    Some(snapshot)
}

fn allocate_global(bytes: &[u8]) -> Option<HGLOBAL> {
    if bytes.is_empty() {
        return None;
    }
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if handle.is_null() {
            return None;
        }
        let pointer = GlobalLock(handle) as *mut u8;
        if pointer.is_null() {
            GlobalFree(handle);
            return None;
        }
        copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        GlobalUnlock(handle);
        Some(handle)
    }
}

/// Восстанавливает ранее снятый буфер обмена (включая пустой буфер).
/// Если буфер снова занят, попытка тихо пропускается.
pub fn restore(owner: HWND, snapshot: &mut ClipboardSnapshot) {
    if !open_clipboard(owner) {
        return;
    }

    unsafe {
        if EmptyClipboard() != 0 {
            for saved in &snapshot.formats {
                let format = match &saved.registered_name {
                    Some(name) => {
                        let wide_name = wide(name);
                        let id = RegisterClipboardFormatW(wide_name.as_ptr());
                        if id != 0 {
                            id
                        } else {
                            saved.format
                        }
                    }
                    None => saved.format,
                };
                if let Some(handle) = allocate_global(&saved.bytes) {
                    if SetClipboardData(format, handle).is_null() {
                        GlobalFree(handle);
                    }
                }
            }

            // После успешного SetClipboardData владельцем HBITMAP становится
            // буфер обмена; обнуляем указатель, чтобы Drop его не удалил.
            for slot in snapshot.bitmaps.iter_mut() {
                if slot.is_null() {
                    continue;
                }
                if !SetClipboardData(CF_BITMAP as u32, *slot).is_null() {
                    *slot = null_mut();
                }
            }
        }
        CloseClipboard();
    }
}

unsafe fn read_text_from_open_clipboard() -> Option<String> {
    let format = CF_UNICODETEXT as u32;
    let handle = GetClipboardData(format);
    if handle.is_null() {
        return None;
    }
    let pointer = GlobalLock(handle) as *const u16;
    if pointer.is_null() {
        return None;
    }

    let max_units = GlobalSize(handle) / std::mem::size_of::<u16>();
    let mut length = 0usize;
    while length < max_units && *pointer.add(length) != 0 {
        length += 1;
    }
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
    GlobalUnlock(handle);
    Some(text)
}

/// Читает Unicode-текст из буфера обмена.
pub fn read_text(owner: HWND) -> Option<String> {
    if !open_clipboard(owner) {
        return None;
    }
    let text = unsafe { read_text_from_open_clipboard() };
    unsafe {
        CloseClipboard();
    }
    text
}

/// Заменяет содержимое буфера обмена на `text` (CF_UNICODETEXT).
pub fn write_text(owner: HWND, text: &str) -> bool {
    if !open_clipboard(owner) {
        return false;
    }

    let ok = unsafe {
        if EmptyClipboard() == 0 {
            false
        } else {
            let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_count = units.len() * std::mem::size_of::<u16>();
            let handle = GlobalAlloc(GMEM_MOVEABLE, byte_count);
            if handle.is_null() {
                false
            } else {
                let pointer = GlobalLock(handle) as *mut u16;
                if pointer.is_null() {
                    GlobalFree(handle);
                    false
                } else {
                    copy_nonoverlapping(units.as_ptr(), pointer, units.len());
                    GlobalUnlock(handle);
                    let format = CF_UNICODETEXT as u32;
                    if SetClipboardData(format, handle).is_null() {
                        GlobalFree(handle);
                        false
                    } else {
                        true
                    }
                }
            }
        }
    };
    unsafe {
        CloseClipboard();
    }
    ok
}

/// Небольшая пауза, чтобы целевое приложение успело обработать вставку
/// до восстановления прежнего содержимого буфера.
pub fn wait_after_paste() {
    sleep_ms(240);
}

/// Пауза перед вставкой: буфер должен быть гарантированно доступен.
pub fn wait_before_paste() {
    sleep_ms(15);
}
