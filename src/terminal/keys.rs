//! Traducción de pulsaciones a las secuencias que espera un programa de terminal.
//!
//! Solo se traducen teclas especiales y combinaciones con Ctrl/Cmd. El texto normal
//! (incluidos acentos y símbolos con Option del teclado español) llega por el sistema
//! de entrada de texto de macOS, no por aquí.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

pub fn to_bytes(keystroke: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let m = keystroke.modifiers;
    let key = keystroke.key.as_str();

    // Cmd: solo edición de línea al estilo macOS; el resto son atajos de la app.
    if m.platform {
        return match key {
            "backspace" => Some(vec![0x15]),
            "left" => Some(vec![0x01]),
            "right" => Some(vec![0x05]),
            _ => None,
        };
    }

    // Option: moverse y borrar por palabras; el resto compone caracteres (@, [, {, ...).
    if m.alt && !m.control {
        return match key {
            "left" => Some(b"\x1bb".to_vec()),
            "right" => Some(b"\x1bf".to_vec()),
            "backspace" => Some(vec![0x1b, 0x7f]),
            _ => None,
        };
    }

    if m.control && !m.alt {
        let byte = match key {
            "space" | "@" | "2" => Some(0x00),
            "[" => Some(0x1b),
            "\\" => Some(0x1c),
            "]" => Some(0x1d),
            "^" | "6" => Some(0x1e),
            "_" | "-" | "/" => Some(0x1f),
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => {
                Some(k.as_bytes()[0].to_ascii_lowercase() - b'a' + 1)
            }
            _ => None,
        };
        if let Some(byte) = byte {
            return Some(vec![byte]);
        }
    }

    // Parámetro xterm de modificadores: 1 + shift(1) + alt(2) + ctrl(4).
    let modifier = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
    let app_cursor = mode.contains(TermMode::APP_CURSOR);

    let csi_letter = |letter: char| -> Vec<u8> {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{letter}").into_bytes()
        } else {
            format!("\x1b[{letter}").into_bytes()
        }
    };
    let csi_tilde = |code: u8| -> Vec<u8> {
        if modifier > 1 {
            format!("\x1b[{code};{modifier}~").into_bytes()
        } else {
            format!("\x1b[{code}~").into_bytes()
        }
    };

    Some(match key {
        // Shift+Enter inserta un salto de línea en Claude Code y similares.
        "enter" if m.shift => b"\x1b\r".to_vec(),
        "enter" => vec![b'\r'],
        "tab" if m.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![b'\t'],
        "backspace" => vec![0x7f],
        "escape" => vec![0x1b],
        "up" => csi_letter('A'),
        "down" => csi_letter('B'),
        "right" => csi_letter('C'),
        "left" => csi_letter('D'),
        "home" => csi_letter('H'),
        "end" => csi_letter('F'),
        "insert" => csi_tilde(2),
        "delete" => csi_tilde(3),
        "pageup" => csi_tilde(5),
        "pagedown" => csi_tilde(6),
        "f1" => b"\x1bOP".to_vec(),
        "f2" => b"\x1bOQ".to_vec(),
        "f3" => b"\x1bOR".to_vec(),
        "f4" => b"\x1bOS".to_vec(),
        "f5" => csi_tilde(15),
        "f6" => csi_tilde(17),
        "f7" => csi_tilde(18),
        "f8" => csi_tilde(19),
        "f9" => csi_tilde(20),
        "f10" => csi_tilde(21),
        "f11" => csi_tilde(23),
        "f12" => csi_tilde(24),
        _ => return None,
    })
}

/// Prepara texto pegado: quita escapes y respeta el modo de pegado entre corchetes.
pub fn paste_bytes(text: &str, mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let clean = text.replace('\x1b', "");
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(spec: &'static str, mode: TermMode) -> Option<Vec<u8>> {
        to_bytes(&Keystroke::parse(spec).unwrap(), mode)
    }

    #[test]
    fn control_letters_map_to_c0() {
        assert_eq!(bytes("ctrl-c", TermMode::empty()), Some(vec![0x03]));
        assert_eq!(bytes("ctrl-d", TermMode::empty()), Some(vec![0x04]));
    }

    #[test]
    fn arrows_respect_application_cursor_mode() {
        assert_eq!(bytes("up", TermMode::empty()), Some(b"\x1b[A".to_vec()));
        assert_eq!(bytes("up", TermMode::APP_CURSOR), Some(b"\x1bOA".to_vec()));
        assert_eq!(bytes("shift-up", TermMode::APP_CURSOR), Some(b"\x1b[1;2A".to_vec()));
    }

    #[test]
    fn plain_text_and_option_symbols_are_left_to_text_input() {
        assert_eq!(bytes("a", TermMode::empty()), None);
        assert_eq!(bytes("alt-2", TermMode::empty()), None);
        assert_eq!(bytes("cmd-c", TermMode::empty()), None);
    }

    #[test]
    fn word_and_line_editing() {
        assert_eq!(bytes("alt-left", TermMode::empty()), Some(b"\x1bb".to_vec()));
        assert_eq!(bytes("cmd-backspace", TermMode::empty()), Some(vec![0x15]));
        assert_eq!(bytes("shift-enter", TermMode::empty()), Some(b"\x1b\r".to_vec()));
    }

    #[test]
    fn paste_uses_brackets_only_when_requested() {
        assert_eq!(paste_bytes("a\nb", TermMode::empty()), b"a\rb".to_vec());
        assert_eq!(
            paste_bytes("a\x1bb", TermMode::BRACKETED_PASTE),
            b"\x1b[200~ab\x1b[201~".to_vec()
        );
    }
}
