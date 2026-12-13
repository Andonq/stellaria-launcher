//! Парсинг LAN-порта из вывода игры.
//!
//! Зеркало `LAN_PORT_REGEXES` и `parse_lan_port_from_line` из
//! `launcher/mc_engine.py`: по строке stdout ищем номер порта, на котором
//! игра открыла LAN-сессию (поддерживаются английские и русские локали).

use regex::Regex;

/// Регулярные паттерны портов LAN (ленивая инициализация через `OnceLock`).
fn lan_port_regexes() -> &'static [Regex] {
    use std::sync::OnceLock;
    static REGEXES: OnceLock<Vec<Regex>> = OnceLock::new();
    REGEXES.get_or_init(|| {
        [
            r"(?i)Local game hosted on port (\d+)",
            r"(?i)Локальная игра запущена на порту (\d+)",
            r"(?i)started on port (\d+)",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("valid LAN port regex"))
        .collect()
    })
}

/// Извлечь номер LAN-порта из строки вывода игры (зеркало
/// `parse_lan_port_from_line`). Возвращает `None`, если порт не найден или
/// выходит за диапазон `1..=65535`.
pub fn parse_lan_port_from_line(line: &str) -> Option<u16> {
    for rx in lan_port_regexes() {
        if let Some(caps) = rx.captures(line) {
            if let Ok(port) = caps[1].parse::<u16>() {
                return Some(port);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_line() {
        assert_eq!(
            parse_lan_port_from_line("[12:00:00] [Server thread/INFO]: Local game hosted on port 54321"),
            Some(54321)
        );
    }

    #[test]
    fn parses_russian_line() {
        assert_eq!(
            parse_lan_port_from_line("[12:00:00] [Server thread/INFO]: Локальная игра запущена на порту 25565"),
            Some(25565)
        );
    }

    #[test]
    fn parses_generic_started_on_port() {
        assert_eq!(parse_lan_port_from_line("Started on port 8080!"), Some(8080));
    }

    #[test]
    fn rejects_out_of_range_ports() {
        // 99999 не парсится как u16 → None.
        assert_eq!(parse_lan_port_from_line("started on port 99999"), None);
        // 70000 тоже вне диапазона u16.
        assert_eq!(parse_lan_port_from_line("Local game hosted on port 70000"), None);
    }

    #[test]
    fn ignores_unrelated_lines() {
        assert_eq!(parse_lan_port_from_line("hello world"), None);
        assert_eq!(parse_lan_port_from_line(""), None);
        assert_eq!(parse_lan_port_from_line("port 12345"), None);
    }

    #[test]
    fn boundary_ports_accepted() {
        assert_eq!(parse_lan_port_from_line("started on port 1"), Some(1));
        assert_eq!(parse_lan_port_from_line("started on port 65535"), Some(65535));
    }
}