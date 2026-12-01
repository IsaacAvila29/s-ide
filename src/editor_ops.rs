//! Operaciones de edición por líneas (las de VSCode que el componente de editor no trae).
//! Funciones puras sobre el texto y la selección, en desplazamientos de bytes.

use std::ops::Range;

#[derive(Debug, PartialEq)]
pub struct Edit {
    pub text: String,
    pub selection: Range<usize>,
}

/// Rango de bytes de las líneas completas que toca la selección, sin el salto final.
fn line_span(text: &str, selection: &Range<usize>) -> Range<usize> {
    let start = text[..selection.start].rfind('\n').map_or(0, |i| i + 1);
    // Una selección que termina justo al inicio de una línea no incluye esa línea.
    let mut end = selection.end;
    if end > selection.start && text[..end].ends_with('\n') {
        end -= 1;
    }
    let end = text[end..].find('\n').map_or(text.len(), |i| end + i);
    start..end.max(start)
}

/// Prefijo de comentario de línea según la extensión; `None` si el lenguaje no tiene.
pub fn comment_prefix(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "go" | "c" | "h" | "cc" | "cpp"
        | "hpp" | "java" | "swift" | "kt" | "cs" | "scss" | "zig" | "proto" | "php" | "dart"
        | "jsonc" => Some("//"),
        "py" | "pyi" | "sh" | "bash" | "zsh" | "fish" | "toml" | "yaml" | "yml" | "rb" | "conf"
        | "ini" | "env" | "gitignore" | "dockerfile" | "makefile" | "mk" | "tf" | "r" => Some("#"),
        "sql" | "lua" | "hs" => Some("--"),
        _ => None,
    }
}

pub fn toggle_comment(text: &str, selection: Range<usize>, prefix: &str) -> Option<Edit> {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    let indent_of = |line: &str| line.len() - line.trim_start().len();
    let content: Vec<&str> = block.lines().filter(|line| !line.trim().is_empty()).collect();
    if content.is_empty() {
        return None;
    }
    let uncomment = content.iter().all(|line| line.trim_start().starts_with(prefix));
    let indent = content.iter().map(|line| indent_of(line)).min().unwrap_or(0);

    let mut out = String::with_capacity(block.len() + content.len() * (prefix.len() + 1));
    let mut first_delta: isize = 0;
    for (index, line) in block.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let before = out.len();
        if line.trim().is_empty() {
            out.push_str(line);
        } else if uncomment {
            let at = indent_of(line);
            let rest = &line[at + prefix.len()..];
            out.push_str(&line[..at]);
            out.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        } else {
            out.push_str(&line[..indent]);
            out.push_str(prefix);
            out.push(' ');
            out.push_str(&line[indent..]);
        }
        if index == 0 {
            first_delta = (out.len() - before) as isize - line.len() as isize;
        }
    }
    let total_delta = out.len() as isize - block.len() as isize;

    let shift = |offset: usize, delta: isize, floor: usize| {
        ((offset as isize + delta).max(floor as isize)) as usize
    };
    let start = shift(selection.start, first_delta, span.start);
    let end = shift(selection.end, total_delta, start);

    let mut new_text = String::with_capacity(text.len() + out.len());
    new_text.push_str(&text[..span.start]);
    new_text.push_str(&out);
    new_text.push_str(&text[span.end..]);
    Some(Edit { text: new_text, selection: start..end })
}

pub fn move_lines(text: &str, selection: Range<usize>, up: bool) -> Option<Edit> {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    if up {
        if span.start == 0 {
            return None;
        }
        let prev_start = text[..span.start - 1].rfind('\n').map_or(0, |i| i + 1);
        let prev = &text[prev_start..span.start - 1];
        let new_text =
            format!("{}{}\n{}{}", &text[..prev_start], block, prev, &text[span.end..]);
        let shift = prev.len() + 1;
        Some(Edit { text: new_text, selection: selection.start - shift..selection.end - shift })
    } else {
        if span.end >= text.len() {
            return None;
        }
        let next_end = text[span.end + 1..].find('\n').map_or(text.len(), |i| span.end + 1 + i);
        let next = &text[span.end + 1..next_end];
        let new_text =
            format!("{}{}\n{}{}", &text[..span.start], next, block, &text[next_end..]);
        let shift = next.len() + 1;
        Some(Edit { text: new_text, selection: selection.start + shift..selection.end + shift })
    }
}

pub fn duplicate_lines(text: &str, selection: Range<usize>, down: bool) -> Option<Edit> {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    let new_text = format!("{}{}\n{}", &text[..span.start], block, &text[span.start..]);
    let shift = if down { block.len() + 1 } else { 0 };
    Some(Edit { text: new_text, selection: selection.start + shift..selection.end + shift })
}

pub fn delete_lines(text: &str, selection: Range<usize>) -> Option<Edit> {
    let span = line_span(text, &selection);
    let (start, end) = if span.end < text.len() {
        (span.start, span.end + 1)
    } else {
        // Última línea: se lleva el salto anterior.
        (span.start.saturating_sub(1), span.end)
    };
    let new_text = format!("{}{}", &text[..start], &text[end..]);
    let cursor = if span.end < text.len() {
        span.start
    } else {
        new_text[..start].rfind('\n').map_or(0, |i| i + 1)
    };
    Some(Edit { text: new_text, selection: cursor..cursor })
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Palabra bajo el cursor.
pub fn word_at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let start = text[..cursor]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| is_word(*ch))
        .last()
        .map_or(cursor, |(i, _)| i);
    let end = text[cursor..]
        .char_indices()
        .find(|(_, ch)| !is_word(*ch))
        .map_or(text.len(), |(i, _)| cursor + i);
    (start < end).then_some(start..end)
}

/// Siguiente aparición del texto seleccionado, dando la vuelta al final del archivo.
pub fn next_occurrence(text: &str, selection: &Range<usize>) -> Option<Range<usize>> {
    let needle = &text[selection.clone()];
    if needle.is_empty() {
        return None;
    }
    let found = text[selection.end..]
        .find(needle)
        .map(|i| selection.end + i)
        .or_else(|| text[..selection.start].find(needle))?;
    Some(found..found + needle.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "fn a() {\n    uno();\n    dos();\n}\n";

    #[test]
    fn comments_and_uncomments_at_the_shared_indent() {
        let commented = toggle_comment(TEXT, 13..24, "//").unwrap();
        assert_eq!(commented.text, "fn a() {\n    // uno();\n    // dos();\n}\n");
        assert_eq!(commented.selection, 16..30);

        let restored = toggle_comment(&commented.text, commented.selection, "//").unwrap();
        assert_eq!(restored.text, TEXT);
        assert_eq!(restored.selection, 13..24);
    }

    #[test]
    fn comment_skips_blank_lines_and_keeps_cursor_in_line() {
        let edit = toggle_comment("a\n\nb", 0..4, "#").unwrap();
        assert_eq!(edit.text, "# a\n\n# b");
        let edit = toggle_comment("# a", 1..1, "#").unwrap();
        assert_eq!(edit, Edit { text: "a".into(), selection: 0..0 });
        assert_eq!(toggle_comment("\n\n", 0..0, "#"), None);
    }

    #[test]
    fn moves_lines_and_stops_at_the_edges() {
        let down = move_lines(TEXT, 13..13, false).unwrap();
        assert_eq!(down.text, "fn a() {\n    dos();\n    uno();\n}\n");
        assert_eq!(down.selection, 24..24);
        let up = move_lines(&down.text, down.selection, true).unwrap();
        assert_eq!(up.text, TEXT);
        assert_eq!(up.selection, 13..13);

        assert_eq!(move_lines(TEXT, 0..0, true), None);
        assert_eq!(move_lines("a\nb", 2..2, false), None);
    }

    #[test]
    fn selection_ending_at_line_start_excludes_that_line() {
        // Seleccionada la línea "uno" completa con su salto: solo se mueve esa.
        let edit = move_lines("uno\ndos\ntres", 0..4, false).unwrap();
        assert_eq!(edit.text, "dos\nuno\ntres");
    }

    #[test]
    fn duplicates_lines_up_and_down() {
        let down = duplicate_lines("a\nb", 0..0, true).unwrap();
        assert_eq!(down, Edit { text: "a\na\nb".into(), selection: 2..2 });
        let up = duplicate_lines("a\nb", 2..3, false).unwrap();
        assert_eq!(up, Edit { text: "a\nb\nb".into(), selection: 2..3 });
    }

    #[test]
    fn deletes_lines_including_the_last_one() {
        assert_eq!(delete_lines("a\nb\nc", 2..2).unwrap(), Edit { text: "a\nc".into(), selection: 2..2 });
        assert_eq!(delete_lines("a\nb\nc", 4..5).unwrap(), Edit { text: "a\nb".into(), selection: 2..2 });
        assert_eq!(delete_lines("solo", 1..1).unwrap(), Edit { text: "".into(), selection: 0..0 });
    }

    #[test]
    fn finds_words_and_next_occurrences() {
        let text = "foo bar foo_bar foo";
        assert_eq!(word_at(text, 1), Some(0..3));
        assert_eq!(word_at(text, 10), Some(8..15));
        assert_eq!(word_at("a  b", 2), None);
        assert_eq!(next_occurrence(text, &(0..3)), Some(8..11));
        assert_eq!(next_occurrence(text, &(16..19)), Some(0..3));
        assert_eq!(next_occurrence(text, &(4..4)), None);
    }

    #[test]
    fn knows_comment_prefixes() {
        assert_eq!(comment_prefix("RS"), Some("//"));
        assert_eq!(comment_prefix("py"), Some("#"));
        assert_eq!(comment_prefix("sql"), Some("--"));
        assert_eq!(comment_prefix("md"), None);
    }
}
