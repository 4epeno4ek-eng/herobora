//! Чтение выделенного текста через UI Automation — без использования буфера обмена.
//!
//! Работает для приложений, которые предоставляют TextPattern (Word, браузеры,
//! Electron, современные редакторы и т. п.). Если приложение не отдаёт выделенный
//! текст через UI Automation, возвращается `Unsupported`, и основной код
//! пробует другой способ (Win32 Edit или резервный путь через буфер обмена).

use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    UIA_IsReadOnlyAttributeId, UIA_TextPatternId,
};

use crate::winutil::debug_log;

/// Результат чтения выделения через UI Automation.
pub enum UiaSelection {
    /// Выделенный текст в редактируемом элементе.
    Text(String),
    /// TextPattern доступен, но выделения нет или элемент только для чтения —
    /// заменять нечего, резервный способ не нужен.
    Stop,
    /// UI Automation не смог прочитать именно это выделение.
    Unsupported,
}

pub struct Uia {
    automation: IUIAutomation,
}

impl Uia {
    /// Создаёт объект UI Automation. Должен вызываться в COM-инициализированном
    /// потоке (см. `CoInitializeEx` в `main`).
    pub fn new() -> Option<Self> {
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            Some(Self { automation })
        }
    }

    /// Пытается получить выделенный текст из элемента в фокусе.
    pub fn selected_editable_text(&self) -> UiaSelection {
        unsafe {
            let focused = match self.automation.GetFocusedElement() {
                Ok(element) => element,
                Err(error) => {
                    debug_log(&format!("uia: GetFocusedElement failed: {error:?}"));
                    return UiaSelection::Unsupported;
                }
            };

            match selection_from_element(&focused) {
                UiaSelection::Unsupported => {}
                other => return other,
            }

            // Иногда фокус находится на дочернем элементе, а TextPattern
            // предоставляет родитель (например, поле внутри составного контрола).
            let walker = match self.automation.ControlViewWalker() {
                Ok(walker) => walker,
                Err(_) => return UiaSelection::Unsupported,
            };
            let mut element = focused;
            for _ in 0..4 {
                let Ok(parent) = walker.GetParentElement(&element) else {
                    break;
                };
                match selection_from_element(&parent) {
                    UiaSelection::Unsupported => element = parent,
                    other => return other,
                }
            }
            UiaSelection::Unsupported
        }
    }
}

/// Проверяет, что VARIANT содержит логическое значение `false`.
/// Для атрибута IsReadOnly это означает «поле доступно для редактирования».
unsafe fn variant_is_false(value: &VARIANT) -> bool {
    let inner = &*value.Anonymous.Anonymous;
    if inner.vt != VT_BOOL {
        return false;
    }
    inner.Anonymous.boolVal.0 == 0
}

unsafe fn selection_from_element(element: &IUIAutomationElement) -> UiaSelection {
    // GetCurrentPatternAs в windows-rs 0.61 может вернуть S_OK с пустым
    // указателем для неподдерживаемого шаблона, поэтому получаем IUnknown
    // через GetCurrentPattern и приводим его к нужному интерфейсу сами.
    let pattern: IUIAutomationTextPattern = match element
        .GetCurrentPattern(UIA_TextPatternId)
        .and_then(|unknown| unknown.cast())
    {
        Ok(pattern) => pattern,
        Err(_) => return UiaSelection::Unsupported,
    };

    let ranges = match pattern.GetSelection() {
        Ok(ranges) => ranges,
        Err(_) => return UiaSelection::Unsupported,
    };
    let count = match ranges.Length() {
        Ok(count) => count,
        Err(_) => return UiaSelection::Unsupported,
    };

    // 0 — курсор без выделения. >1 — мультивыделение, для которого непонятно,
    // куда вставлять один перевод; такой случай обрабатываем резервным способом.
    if count == 0 {
        return UiaSelection::Stop;
    }
    if count != 1 {
        return UiaSelection::Unsupported;
    }

    let range = match ranges.GetElement(0) {
        Ok(range) => range,
        Err(_) => return UiaSelection::Unsupported,
    };

    let read_only = match range.GetAttributeValue(UIA_IsReadOnlyAttributeId) {
        Ok(value) => value,
        Err(_) => return UiaSelection::Unsupported,
    };
    if !variant_is_false(&read_only) {
        // Текст только для чтения (веб-страница, PDF и т. п.) — заменять нельзя,
        // иначе синтетический ввод мог бы уйти не туда.
        return UiaSelection::Stop;
    }

    let text = match range.GetText(-1) {
        Ok(text) => text.to_string(),
        Err(_) => return UiaSelection::Unsupported,
    };
    if text.is_empty() {
        UiaSelection::Stop
    } else {
        UiaSelection::Text(text)
    }
}
