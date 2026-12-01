//! Posiciones y rutas entre el editor y el servidor.
//!
//! LSP cuenta las columnas en unidades UTF-16; el editor de `gpui-kit` las cuenta en
//! caracteres. Fuera del ASCII no coinciden (emojis, por ejemplo), así que todo lo que
//! entra o sale se convierte aquí.

use std::path::{Path, PathBuf};

use lsp_types::{Position, Range};

/// Posición LSP (columna UTF-16) de un desplazamiento en bytes del texto.
pub fn offset_to_lsp(text: &str, offset: usize) -> Position {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line = text[..line_start].matches('\n').count();
    let character = text[line_start..offset].encode_utf16().count();
    Position::new(line as u32, character as u32)
}

/// Posición del servidor (columna UTF-16) a la del editor (columna en caracteres).
pub fn lsp_to_editor(text: &str, position: Position) -> Position {
    let Some(line) = text.split('\n').nth(position.line as usize) else {
        return position;
    };
    let mut units = 0;
    let mut chars = 0;
    for ch in line.chars() {
        if units >= position.character as usize {
            break;
        }
        units += ch.len_utf16();
        chars += 1;
    }
    Position::new(position.line, chars)
}

/// Desplazamiento en bytes de una posición LSP (columna UTF-16), acotado al texto.
pub fn lsp_to_offset(text: &str, position: Position) -> usize {
    let mut line_start = 0;
    for _ in 0..position.line {
        match text[line_start..].find('\n') {
            Some(index) => line_start += index + 1,
            None => return text.len(),
        }
    }
    let line_end = text[line_start..].find('\n').map_or(text.len(), |index| line_start + index);
    let mut units = 0;
    for (index, ch) in text[line_start..line_end].char_indices() {
        if units >= position.character as usize {
            return line_start + index;
        }
        units += ch.len_utf16();
    }
    line_end
}

/// Posición del editor (columna en caracteres) de un desplazamiento en bytes.
pub fn offset_to_editor(text: &str, offset: usize) -> Position {
    lsp_to_editor(text, offset_to_lsp(text, offset))
}

pub fn range_to_editor(text: &str, range: Range) -> Range {
    Range::new(lsp_to_editor(text, range.start), lsp_to_editor(text, range.end))
}

/// Inicio del identificador que termina en `offset` (lo que el usuario lleva escrito).
pub fn word_start(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_alphanumeric() || *ch == '_' || *ch == '$')
        .last()
        .map_or(offset, |(index, _)| index)
}

/// `file://` con los caracteres especiales escapados.
pub fn path_to_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Ruta local de una URI `file://`; `None` para cualquier otro esquema.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // `file://host/ruta`: solo se aceptan las locales (sin host o `localhost`).
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                decoded.push(byte);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    let path = PathBuf::from(String::from_utf8(decoded).ok()?);
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_become_utf16_columns() {
        let text = "fn a() {}\nlet 😀x = 1;\n";
        assert_eq!(offset_to_lsp(text, 0), Position::new(0, 0));
        assert_eq!(offset_to_lsp(text, 3), Position::new(0, 3));
        let x = text.find('x').unwrap();
        // El emoji ocupa dos unidades UTF-16.
        assert_eq!(offset_to_lsp(text, x), Position::new(1, 6));
        assert_eq!(offset_to_lsp(text, text.len()), Position::new(2, 0));
    }

    #[test]
    fn utf16_columns_become_character_columns() {
        let text = "fn a() {}\nlet 😀x = 1;\n";
        assert_eq!(lsp_to_editor(text, Position::new(1, 6)), Position::new(1, 5));
        assert_eq!(lsp_to_editor(text, Position::new(0, 3)), Position::new(0, 3));
        // Una línea que no existe se deja como está.
        assert_eq!(lsp_to_editor(text, Position::new(9, 2)), Position::new(9, 2));
    }

    #[test]
    fn utf16_positions_become_byte_offsets() {
        let text = "fn a() {}\nlet 😀x = 1;\n";
        let x = text.find('x').unwrap();
        assert_eq!(lsp_to_offset(text, Position::new(1, 6)), x);
        assert_eq!(lsp_to_offset(text, Position::new(0, 99)), 9);
        assert_eq!(lsp_to_offset(text, Position::new(9, 0)), text.len());
        assert_eq!(offset_to_editor(text, x), Position::new(1, 5));
    }

    #[test]
    fn finds_the_word_being_typed() {
        assert_eq!(word_start("let foo_bar", 11), 4);
        assert_eq!(word_start("obj.", 4), 4);
        assert_eq!(word_start("this.$ref", 9), 5);
        assert_eq!(word_start("", 0), 0);
    }

    #[test]
    fn file_uris_round_trip() {
        let path = Path::new("/Users/yo/Mis Proyectos/año/main.rs");
        let uri = path_to_uri(path);
        assert_eq!(uri, "file:///Users/yo/Mis%20Proyectos/a%C3%B1o/main.rs");
        assert_eq!(uri_to_path(&uri).as_deref(), Some(path));
        assert_eq!(uri_to_path("https://docs.rs/x"), None);
    }
}
