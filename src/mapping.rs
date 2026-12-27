use serde::{Deserialize, Serialize};

/// Направление перевода. `Auto` определяет направление по составу текста.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Auto,
    RuToEn,
    EnToRu,
}

impl Direction {
    pub const ALL: [Direction; 3] = [Direction::Auto, Direction::RuToEn, Direction::EnToRu];

    pub fn label_ru(self) -> &'static str {
        match self {
            Direction::Auto => "Автоматически: русский ↔ английский",
            Direction::RuToEn => "Только русский → английский",
            Direction::EnToRu => "Только английский → русский",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Direction::Auto => 0,
            Direction::RuToEn => 1,
            Direction::EnToRu => 2,
        }
    }

    pub fn from_index(index: usize) -> Direction {
        match index {
            1 => Direction::RuToEn,
            2 => Direction::EnToRu,
            _ => Direction::Auto,
        }
    }
}

fn is_russian_letter(ch: char) -> bool {
    matches!(ch, 'А'..='Я' | 'а'..='я' | 'Ё' | 'ё')
}

/// Выбирает конкретное направление перевода.
///
/// В автоматическом режиме:
/// - если в тексте есть только кириллица — русский → английский;
/// - если только латиница — английский → русский;
/// - если есть и то и другое — побеждает преобладающая письменность;
/// - если букв нет вовсе — используется раскладка активного окна.
pub fn resolve_direction(
    preference: Direction,
    text: &str,
    active_layout_is_russian: bool,
) -> Direction {
    match preference {
        Direction::RuToEn | Direction::EnToRu => preference,
        Direction::Auto => {
            let mut cyrillic = 0usize;
            let mut latin = 0usize;
            for ch in text.chars() {
                if is_russian_letter(ch) {
                    cyrillic += 1;
                } else if ch.is_ascii_alphabetic() {
                    latin += 1;
                }
            }

            if cyrillic > latin {
                Direction::RuToEn
            } else if latin > cyrillic {
                Direction::EnToRu
            } else if cyrillic > 0 {
                Direction::RuToEn
            } else if latin > 0 {
                Direction::EnToRu
            } else if active_layout_is_russian {
                Direction::RuToEn
            } else {
                Direction::EnToRu
            }
        }
    }
}

/// Переводит текст в соответствии с выбранным режимом.
pub fn translate(text: &str, preference: Direction, active_layout_is_russian: bool) -> String {
    let direction = resolve_direction(preference, text, active_layout_is_russian);
    match direction {
        Direction::RuToEn => text.chars().map(|ch| ru_to_en(ch).unwrap_or(ch)).collect(),
        Direction::EnToRu => text.chars().map(|ch| en_to_ru(ch).unwrap_or(ch)).collect(),
        Direction::Auto => unreachable!("resolve_direction never returns Auto"),
    }
}

/// Символ, который получится при наборе этого же физического ключа
/// в английской раскладке (Windows, стандартная раскладка США).
fn ru_to_en(ch: char) -> Option<char> {
    Some(match ch {
        // Нижний регистр: йцукенгшщзхъфывапролджэячсмитьбюё
        'й' => 'q',
        'ц' => 'w',
        'у' => 'e',
        'к' => 'r',
        'е' => 't',
        'н' => 'y',
        'г' => 'u',
        'ш' => 'i',
        'щ' => 'o',
        'з' => 'p',
        'х' => '[',
        'ъ' => ']',
        'ф' => 'a',
        'ы' => 's',
        'в' => 'd',
        'а' => 'f',
        'п' => 'g',
        'р' => 'h',
        'о' => 'j',
        'л' => 'k',
        'д' => 'l',
        'ж' => ';',
        'э' => '\'',
        'я' => 'z',
        'ч' => 'x',
        'с' => 'c',
        'м' => 'v',
        'и' => 'b',
        'т' => 'n',
        'ь' => 'm',
        'б' => ',',
        'ю' => '.',
        'ё' => '`',
        // Верхний регистр
        'Й' => 'Q',
        'Ц' => 'W',
        'У' => 'E',
        'К' => 'R',
        'Е' => 'T',
        'Н' => 'Y',
        'Г' => 'U',
        'Ш' => 'I',
        'Щ' => 'O',
        'З' => 'P',
        'Х' => '{',
        'Ъ' => '}',
        'Ф' => 'A',
        'Ы' => 'S',
        'В' => 'D',
        'А' => 'F',
        'П' => 'G',
        'Р' => 'H',
        'О' => 'J',
        'Л' => 'K',
        'Д' => 'L',
        'Ж' => ':',
        'Э' => '"',
        'Я' => 'Z',
        'Ч' => 'X',
        'С' => 'C',
        'М' => 'V',
        'И' => 'B',
        'Т' => 'N',
        'Ь' => 'M',
        'Б' => '<',
        'Ю' => '>',
        'Ё' => '~',
        // Знаки препинания русской раскладки
        '"' => '@',
        '№' => '#',
        ';' => '$',
        ':' => '^',
        '?' => '&',
        '.' => '/',
        ',' => '?',
        '\\' => '\\',
        '/' => '|',
        _ => return None,
    })
}

/// Символ, который получится при наборе этого же физического ключа
/// в русской раскладке (Windows, стандартная раскладка RU).
fn en_to_ru(ch: char) -> Option<char> {
    Some(match ch {
        // Нижний регистр: qwertyuiop[]asdfghjkl;'zxcvbnm,./`
        'q' => 'й',
        'w' => 'ц',
        'e' => 'у',
        'r' => 'к',
        't' => 'е',
        'y' => 'н',
        'u' => 'г',
        'i' => 'ш',
        'o' => 'щ',
        'p' => 'з',
        '[' => 'х',
        ']' => 'ъ',
        'a' => 'ф',
        's' => 'ы',
        'd' => 'в',
        'f' => 'а',
        'g' => 'п',
        'h' => 'р',
        'j' => 'о',
        'k' => 'л',
        'l' => 'д',
        ';' => 'ж',
        '\'' => 'э',
        'z' => 'я',
        'x' => 'ч',
        'c' => 'с',
        'v' => 'м',
        'b' => 'и',
        'n' => 'т',
        'm' => 'ь',
        ',' => 'б',
        '.' => 'ю',
        '`' => 'ё',
        '\\' => '\\',
        // Верхний регистр
        'Q' => 'Й',
        'W' => 'Ц',
        'E' => 'У',
        'R' => 'К',
        'T' => 'Е',
        'Y' => 'Н',
        'U' => 'Г',
        'I' => 'Ш',
        'O' => 'Щ',
        'P' => 'З',
        '{' => 'Х',
        '}' => 'Ъ',
        'A' => 'Ф',
        'S' => 'Ы',
        'D' => 'В',
        'F' => 'А',
        'G' => 'П',
        'H' => 'Р',
        'J' => 'О',
        'K' => 'Л',
        'L' => 'Д',
        ':' => 'Ж',
        '"' => 'Э',
        'Z' => 'Я',
        'X' => 'Ч',
        'C' => 'С',
        'V' => 'М',
        'B' => 'И',
        'N' => 'Т',
        'M' => 'Ь',
        '<' => 'Б',
        '>' => 'Ю',
        '|' => '/',
        '~' => 'Ё',
        // Знаки препинания английской раскладки
        '@' => '"',
        '#' => '№',
        '$' => ';',
        '^' => ':',
        '&' => '?',
        '/' => '.',
        '?' => ',',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Пары «английский символ — русский символ» для одного и того же физического ключа.
    const PAIRS: &[(&str, &str)] = &[
        ("`", "ё"),
        ("q", "й"),
        ("w", "ц"),
        ("e", "у"),
        ("r", "к"),
        ("t", "е"),
        ("y", "н"),
        ("u", "г"),
        ("i", "ш"),
        ("o", "щ"),
        ("p", "з"),
        ("[", "х"),
        ("]", "ъ"),
        ("\\", "\\"),
        ("a", "ф"),
        ("s", "ы"),
        ("d", "в"),
        ("f", "а"),
        ("g", "п"),
        ("h", "р"),
        ("j", "о"),
        ("k", "л"),
        ("l", "д"),
        (";", "ж"),
        ("'", "э"),
        ("z", "я"),
        ("x", "ч"),
        ("c", "с"),
        ("v", "м"),
        ("b", "и"),
        ("n", "т"),
        ("m", "ь"),
        (",", "б"),
        (".", "ю"),
        ("/", "."),
        ("~", "Ё"),
        ("Q", "Й"),
        ("W", "Ц"),
        ("E", "У"),
        ("R", "К"),
        ("T", "Е"),
        ("Y", "Н"),
        ("U", "Г"),
        ("I", "Ш"),
        ("O", "Щ"),
        ("P", "З"),
        ("{", "Х"),
        ("}", "Ъ"),
        ("|", "/"),
        ("A", "Ф"),
        ("S", "Ы"),
        ("D", "В"),
        ("F", "А"),
        ("G", "П"),
        ("H", "Р"),
        ("J", "О"),
        ("K", "Л"),
        ("L", "Д"),
        (":", "Ж"),
        ("\"", "Э"),
        ("Z", "Я"),
        ("X", "Ч"),
        ("C", "С"),
        ("V", "М"),
        ("B", "И"),
        ("N", "Т"),
        ("M", "Ь"),
        ("<", "Б"),
        (">", "Ю"),
        ("?", ","),
        ("!", "!"),
        ("@", "\""),
        ("#", "№"),
        ("$", ";"),
        ("%", "%"),
        ("^", ":"),
        ("&", "?"),
        ("*", "*"),
        ("(", "("),
        (")", ")"),
        ("_", "_"),
        ("+", "+"),
    ];

    #[test]
    fn en_to_ru_every_key() {
        for (en, ru) in PAIRS {
            let got = translate(en, Direction::EnToRu, false);
            assert_eq!(got, *ru, "EN {en:?} should become RU {ru:?}");
        }
    }

    #[test]
    fn ru_to_en_every_key() {
        for (en, ru) in PAIRS {
            let got = translate(ru, Direction::RuToEn, true);
            assert_eq!(got, *en, "RU {ru:?} should become EN {en:?}");
        }
    }

    #[test]
    fn every_key_roundtrips_in_both_directions() {
        for (en, ru) in PAIRS {
            let en_roundtrip = translate(
                &translate(en, Direction::EnToRu, false),
                Direction::RuToEn,
                true,
            );
            assert_eq!(en_roundtrip, *en, "roundtrip EN -> RU -> EN for {en:?}");

            let ru_roundtrip = translate(
                &translate(ru, Direction::RuToEn, true),
                Direction::EnToRu,
                false,
            );
            assert_eq!(ru_roundtrip, *ru, "roundtrip RU -> EN -> RU for {ru:?}");
        }
    }

    #[test]
    fn auto_detects_direction_by_letters() {
        assert_eq!(translate("ghbdtn", Direction::Auto, true), "привет");
        assert_eq!(translate("привет", Direction::Auto, false), "ghbdtn");
        assert_eq!(translate("Hello", Direction::Auto, true), "Руддщ");
        assert_eq!(translate("Руддщ", Direction::Auto, false), "Hello");
    }

    #[test]
    fn translates_words_and_punctuation() {
        assert_eq!(
            translate("Ghbdtn? vbh!", Direction::Auto, true),
            "Привет, мир!"
        );
        assert_eq!(
            translate("Привет, мир!", Direction::Auto, false),
            "Ghbdtn? vbh!"
        );
        assert_eq!(
            translate("Hello, world!", Direction::Auto, true),
            "Руддщб цщкдв!"
        );
        assert_eq!(
            translate("Руддщб цщкдв!", Direction::Auto, false),
            "Hello, world!"
        );
        assert_eq!(translate("«Привет»", Direction::RuToEn, true), "«Ghbdtn»");
        assert_eq!(
            translate("12345 +-=()", Direction::Auto, true),
            "12345 +-=()"
        );
    }

    #[test]
    fn fixed_direction_leaves_other_script_untouched() {
        assert_eq!(
            translate("привет hello", Direction::RuToEn, true),
            "ghbdtn hello"
        );
        assert_eq!(
            translate("привет hello", Direction::EnToRu, false),
            "привет руддщ"
        );
    }

    #[test]
    fn auto_uses_dominant_script_for_mixed_text() {
        assert_eq!(
            translate("привет мир ok", Direction::Auto, false),
            "ghbdtn vbh ok"
        );
        assert_eq!(
            translate("hello world да", Direction::Auto, true),
            "руддщ цщкдв да"
        );
    }

    #[test]
    fn auto_falls_back_to_active_layout_without_letters() {
        assert_eq!(translate("№;", Direction::Auto, true), "#$");
        assert_eq!(translate("$@", Direction::Auto, false), ";\"");
        assert_eq!(translate("123 !?", Direction::Auto, true), "123 !&");
        assert_eq!(translate("123 !?", Direction::Auto, false), "123 !,");
    }

    #[test]
    fn direction_index_roundtrip() {
        for direction in Direction::ALL {
            assert_eq!(Direction::from_index(direction.index()), direction);
        }
    }
}
