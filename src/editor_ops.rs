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
    comment_lines(text, selection, prefix, None)
}

/// Pone (`Some(true)`), quita (`Some(false)`) o alterna (`None`) el comentario de línea.
pub fn comment_lines(
    text: &str,
    selection: Range<usize>,
    prefix: &str,
    add: Option<bool>,
) -> Option<Edit> {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    let indent_of = |line: &str| line.len() - line.trim_start().len();
    let content: Vec<&str> = block.lines().filter(|line| !line.trim().is_empty()).collect();
    if content.is_empty() {
        return None;
    }
    let commented = |line: &&str| line.trim_start().starts_with(prefix);
    let uncomment = match add {
        Some(add) => !add,
        None => content.iter().all(commented),
    };
    if add == Some(false) && !content.iter().any(commented) {
        return None;
    }
    let indent = content.iter().map(|line| indent_of(line)).min().unwrap_or(0);

    let mut out = String::with_capacity(block.len() + content.len() * (prefix.len() + 1));
    let mut first_delta: isize = 0;
    for (index, line) in block.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let before = out.len();
        if line.trim().is_empty() || (uncomment && !commented(&line)) {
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

/// Inicio de la línea que contiene `offset`.
fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map_or(0, |i| i + 1)
}

/// Final (sin el salto) de la línea que contiene `offset`.
fn line_end(text: &str, offset: usize) -> usize {
    text[offset..].find('\n').map_or(text.len(), |i| offset + i)
}

fn indentation(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Devuelve `text` con `range` sustituido por `with`.
fn splice(text: &str, range: Range<usize>, with: &str) -> String {
    format!("{}{}{}", &text[..range.start], with, &text[range.end..])
}

/// El único tramo que cambia entre `old` y `new`: rango en `old` y texto que lo sustituye.
pub fn changed_span<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let mut start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let mut tail = old[start..]
        .bytes()
        .rev()
        .zip(new[start..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - tail) || !new.is_char_boundary(new.len() - tail) {
        tail -= 1;
    }
    (start..old.len() - tail, &new[start..new.len() - tail])
}

/// Las líneas completas de la selección, con salto final: lo que copia Cmd+C sin selección.
pub fn lines_text(text: &str, selection: Range<usize>) -> String {
    format!("{}\n", &text[line_span(text, &selection)])
}

/// Pega líneas copiadas enteras encima de la línea del cursor.
pub fn paste_lines(text: &str, selection: Range<usize>, lines: &str) -> Option<Edit> {
    let at = line_start(text, selection.start);
    let cursor = selection.start + lines.len();
    Some(Edit { text: splice(text, at..at, lines), selection: cursor..cursor })
}

/// Cmd+L: extiende la selección a líneas completas; repetido, suma la siguiente.
pub fn select_line(text: &str, selection: Range<usize>) -> Range<usize> {
    let end = line_end(text, selection.end);
    line_start(text, selection.start)..(end + 1).min(text.len())
}

pub fn insert_line_below(text: &str, selection: Range<usize>) -> Option<Edit> {
    let end = line_end(text, selection.end);
    let indent = indentation(&text[line_start(text, selection.end)..end]);
    let cursor = end + 1 + indent.len();
    Some(Edit { text: splice(text, end..end, &format!("\n{indent}")), selection: cursor..cursor })
}

pub fn insert_line_above(text: &str, selection: Range<usize>) -> Option<Edit> {
    let start = line_start(text, selection.start);
    let indent = indentation(&text[start..line_end(text, start)]);
    let cursor = start + indent.len();
    Some(Edit { text: splice(text, start..start, &format!("{indent}\n")), selection: cursor..cursor })
}

/// Une las líneas seleccionadas, o la del cursor con la siguiente.
pub fn join_lines(text: &str, selection: Range<usize>) -> Option<Edit> {
    let span = line_span(text, &selection);
    let mut end = span.end;
    if !text[span.clone()].contains('\n') {
        if end >= text.len() {
            return None;
        }
        end = line_end(text, end + 1);
    }
    let mut parts = text[span.start..end].split('\n');
    let mut joined = parts.next().unwrap_or_default().to_string();
    let mut seam = joined.len();
    for part in parts {
        let part = part.trim_start();
        joined.truncate(joined.trim_end().len());
        seam = joined.len();
        if !joined.is_empty() && !part.is_empty() {
            joined.push(' ');
        }
        joined.push_str(part);
    }
    let cursor = span.start + seam;
    Some(Edit { text: splice(text, span.start..end, &joined), selection: cursor..cursor })
}

/// Todas las apariciones de `needle`.
pub fn occurrences(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    text.match_indices(needle).map(|(i, found)| i..i + found.len()).collect()
}

/// El final de cada línea que toca la selección.
pub fn line_ends(text: &str, selection: Range<usize>) -> Vec<usize> {
    let span = line_span(text, &selection);
    let mut offset = span.start;
    text[span]
        .split('\n')
        .map(|line| {
            let end = offset + line.len();
            offset = end + 1;
            end
        })
        .collect()
}

/// Delimitadores de comentario de bloque según la extensión.
pub fn block_comment(extension: &str) -> Option<(&'static str, &'static str)> {
    match extension.to_ascii_lowercase().as_str() {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "go" | "c" | "h" | "cc" | "cpp"
        | "hpp" | "java" | "swift" | "kt" | "cs" | "css" | "scss" | "less" | "zig" | "proto"
        | "php" | "dart" | "jsonc" | "sql" => Some(("/*", "*/")),
        "html" | "htm" | "xml" | "svg" | "md" | "vue" | "svelte" | "astro" => {
            Some(("<!--", "-->"))
        }
        _ => None,
    }
}

pub fn toggle_block_comment(
    text: &str,
    selection: Range<usize>,
    (open, close): (&str, &str),
) -> Option<Edit> {
    let inner = &text[selection.clone()];
    // Seleccionado el comentario entero, con sus delimitadores.
    if let Some(body) = inner.strip_prefix(open).and_then(|rest| rest.strip_suffix(close)) {
        let body = body.strip_prefix(' ').unwrap_or(body);
        let body = body.strip_suffix(' ').unwrap_or(body);
        let end = selection.start + body.len();
        return Some(Edit {
            text: splice(text, selection.clone(), body),
            selection: selection.start..end,
        });
    }
    // Seleccionado (o con el cursor) justo dentro de los delimitadores.
    let before = &text[..selection.start];
    let after = &text[selection.end..];
    let opened = [format!("{open} "), open.to_string()].into_iter().find(|o| before.ends_with(o));
    let closed = [format!(" {close}"), close.to_string()].into_iter().find(|c| after.starts_with(c));
    if let (Some(opened), Some(closed)) = (opened, closed) {
        let start = selection.start - opened.len();
        return Some(Edit {
            text: splice(text, start..selection.end + closed.len(), inner),
            selection: start..start + inner.len(),
        });
    }
    let start = selection.start + open.len() + 1;
    Some(Edit {
        text: splice(text, selection.clone(), &format!("{open} {inner} {close}")),
        selection: start..start + inner.len(),
    })
}

const BRACKETS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];

/// Pares de paréntesis, corchetes y llaves (sin distinguir cadenas ni comentarios).
fn bracket_pairs(text: &str) -> Vec<(usize, usize)> {
    let mut open: Vec<(usize, u8)> = Vec::new();
    let mut pairs = Vec::new();
    for (index, byte) in text.bytes().enumerate() {
        if let Some((_, close)) = BRACKETS.iter().find(|(o, _)| *o == byte) {
            open.push((index, *close));
        } else if let Some(at) = open.iter().rposition(|(_, close)| *close == byte) {
            pairs.push((open[at].0, index));
            open.truncate(at);
        }
    }
    pairs
}

/// Cmd+Shift+\: posición del paréntesis pareja del que está junto al cursor, o del cierre
/// del par que lo rodea.
pub fn matching_bracket(text: &str, cursor: usize) -> Option<usize> {
    let pairs = bracket_pairs(text);
    let partner = |at: usize| {
        pairs.iter().find_map(|&(open, close)| match at {
            _ if at == open => Some(close),
            _ if at == close => Some(open),
            _ => None,
        })
    };
    partner(cursor).or_else(|| cursor.checked_sub(1).and_then(partner)).or_else(|| {
        pairs
            .iter()
            .filter(|&&(open, close)| open < cursor && cursor <= close)
            .max_by_key(|&&(open, _)| open)
            .map(|&(_, close)| close)
    })
}

/// La siguiente selección más amplia: palabra, comillas, paréntesis, línea y todo.
pub fn expand_selection(text: &str, selection: &Range<usize>) -> Option<Range<usize>> {
    let mut candidates = Vec::new();
    candidates.push(0..text.len());
    if let Some(word) = word_at(text, selection.start) {
        candidates.push(word);
    }
    for (open, close) in bracket_pairs(text) {
        candidates.push(open + 1..close);
        candidates.push(open..close + 1);
    }
    let span = line_span(text, selection);
    let line = &text[span.clone()];
    candidates.push(span.start + indentation(line).len()..span.start + line.trim_end().len().max(indentation(line).len()));
    candidates.push(span.clone());
    if !line.contains('\n') {
        for quote in ['"', '\'', '`'] {
            let marks: Vec<usize> = line.match_indices(quote).map(|(i, _)| span.start + i).collect();
            for pair in marks.as_chunks::<2>().0 {
                candidates.push(pair[0] + 1..pair[1]);
                candidates.push(pair[0]..pair[1] + 1);
            }
        }
    }
    candidates
        .into_iter()
        .filter(|c| c.start <= selection.start && selection.end <= c.end && c.len() > selection.len())
        .min_by_key(|c| c.len())
}

pub fn trim_trailing_whitespace(text: &str, selection: Range<usize>) -> Option<Edit> {
    let mut out = String::with_capacity(text.len());
    // Tramos eliminados, en posiciones del texto original.
    let mut removed: Vec<Range<usize>> = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let trimmed = content.trim_end_matches([' ', '\t']);
        out.push_str(trimmed);
        out.push_str(&line[content.len()..]);
        if trimmed.len() < content.len() {
            removed.push(offset + trimmed.len()..offset + content.len());
        }
        offset += line.len();
    }
    if removed.is_empty() {
        return None;
    }
    let map = |at: usize| {
        at - removed.iter().map(|r| at.clamp(r.start, r.end) - r.start).sum::<usize>()
    };
    Some(Edit { text: out, selection: map(selection.start)..map(selection.end) })
}

/// Ctrl+T: intercambia los caracteres a los lados del cursor.
pub fn transpose(text: &str, selection: Range<usize>) -> Option<Edit> {
    if !selection.is_empty() {
        return None;
    }
    let mut cursor = selection.start;
    // Al final de la línea se intercambian los dos últimos.
    if cursor == line_end(text, cursor) {
        cursor -= text[line_start(text, cursor)..cursor].chars().next_back()?.len_utf8();
    }
    let left = text[line_start(text, cursor)..cursor].chars().next_back()?;
    let right = text[cursor..].chars().next()?;
    let range = cursor - left.len_utf8()..cursor + right.len_utf8();
    let end = range.end;
    Some(Edit { text: splice(text, range, &format!("{right}{left}")), selection: end..end })
}

/// Ctrl+O: parte la línea dejando el cursor donde estaba.
pub fn open_line(text: &str, selection: Range<usize>) -> Option<Edit> {
    Some(Edit {
        text: splice(text, selection.clone(), "\n"),
        selection: selection.start..selection.start,
    })
}

/// Qué bloque plegar (`fold`) o desplegar con el cursor en `line`: el más interno que la
/// contenga y esté en el estado contrario. Los bloques son `(inicio, fin, plegado)`.
pub fn fold_target(blocks: &[(usize, usize, bool)], line: usize, fold: bool) -> Option<usize> {
    blocks
        .iter()
        .filter(|&&(start, end, folded)| start <= line && line <= end && folded != fold)
        .map(|&(start, ..)| start)
        .max()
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
    fn changed_span_respects_char_boundaries() {
        assert_eq!(changed_span("a\nb\nc", "b\na\nc"), (0..3, "b\na"));
        assert_eq!(changed_span("año", "añ"), (3..4, ""));
        assert_eq!(changed_span("é", "è"), (0..2, "è"));
        assert_eq!(changed_span("aa", "aaa"), (2..2, "a"));
    }

    #[test]
    fn copies_and_pastes_whole_lines() {
        assert_eq!(lines_text("uno\ndos", 1..1), "uno\n");
        let edit = paste_lines("a\nb", 3..3, "x\n").unwrap();
        assert_eq!(edit, Edit { text: "a\nx\nb".into(), selection: 5..5 });
    }

    #[test]
    fn selects_inserts_and_joins_lines() {
        assert_eq!(select_line("ab\ncd\nef", 1..1), 0..3);
        assert_eq!(select_line("ab\ncd\nef", 0..3), 0..6);
        let below = insert_line_below("  a\nb", 1..1).unwrap();
        assert_eq!(below, Edit { text: "  a\n  \nb".into(), selection: 6..6 });
        let above = insert_line_above("a\n  b", 4..4).unwrap();
        assert_eq!(above, Edit { text: "a\n  \n  b".into(), selection: 4..4 });
        assert_eq!(join_lines("a  \n   b\nc", 0..0).unwrap().text, "a b\nc");
        assert_eq!(join_lines("a\nb\nc", 0..5).unwrap().text, "a b c");
        assert_eq!(join_lines("a", 0..0), None);
    }

    #[test]
    fn finds_all_occurrences_and_line_ends() {
        assert_eq!(occurrences("ab ab", "ab"), [0..2, 3..5]);
        assert!(occurrences("ab", "").is_empty());
        assert_eq!(line_ends("ab\nc\nd", 0..4), [2, 4]);
    }

    #[test]
    fn adds_and_removes_comments_explicitly() {
        assert_eq!(comment_lines("# a\nb", 0..5, "#", Some(true)).unwrap().text, "# # a\n# b");
        assert_eq!(comment_lines("# a\nb", 0..5, "#", Some(false)).unwrap().text, "a\nb");
        assert_eq!(comment_lines("a", 0..0, "#", Some(false)), None);
    }

    #[test]
    fn toggles_block_comments() {
        let marks = ("/*", "*/");
        let on = toggle_block_comment("a bc d", 2..4, marks).unwrap();
        assert_eq!(on, Edit { text: "a /* bc */ d".into(), selection: 5..7 });
        let off = toggle_block_comment(&on.text, on.selection, marks).unwrap();
        assert_eq!(off, Edit { text: "a bc d".into(), selection: 2..4 });
        assert_eq!(toggle_block_comment("/* x */", 0..7, marks).unwrap().text, "x");
        assert_eq!(block_comment("py"), None);
    }

    #[test]
    fn jumps_between_brackets_and_expands_selection() {
        let text = "f(a[0], \"x y\")";
        assert_eq!(matching_bracket(text, 1), Some(13));
        assert_eq!(matching_bracket(text, 14), Some(1));
        assert_eq!(matching_bracket(text, 7), Some(13));
        assert_eq!(matching_bracket("abc", 1), None);
        assert_eq!(expand_selection(text, &(9..9)), Some(9..10));
        assert_eq!(expand_selection(text, &(9..10)), Some(9..12));
        assert_eq!(expand_selection(text, &(9..12)), Some(8..13));
        assert_eq!(expand_selection(text, &(8..13)), Some(2..13));
        assert_eq!(expand_selection(text, &(0..14)), None);
    }

    #[test]
    fn trims_transposes_and_opens_lines() {
        let edit = trim_trailing_whitespace("a  \nb \t\r\nc", 8..8).unwrap();
        assert_eq!(edit, Edit { text: "a\nb\r\nc".into(), selection: 4..4 });
        assert_eq!(trim_trailing_whitespace("a\n", 0..0), None);
        assert_eq!(transpose("abc", 1..1).unwrap(), Edit { text: "bac".into(), selection: 2..2 });
        assert_eq!(transpose("abc", 3..3).unwrap().text, "acb");
        assert_eq!(transpose("abc", 0..0), None);
        assert_eq!(open_line("ab", 1..1).unwrap(), Edit { text: "a\nb".into(), selection: 1..1 });
    }

    #[test]
    fn picks_the_innermost_block_to_fold() {
        let blocks = [(0, 10, false), (2, 5, false), (7, 9, true)];
        assert_eq!(fold_target(&blocks, 3, true), Some(2));
        assert_eq!(fold_target(&blocks, 8, true), Some(0));
        assert_eq!(fold_target(&blocks, 7, false), Some(7));
        assert_eq!(fold_target(&blocks, 3, false), None);
    }

    #[test]
    fn knows_comment_prefixes() {
        assert_eq!(comment_prefix("RS"), Some("//"));
        assert_eq!(comment_prefix("py"), Some("#"));
        assert_eq!(comment_prefix("sql"), Some("--"));
        assert_eq!(comment_prefix("md"), None);
    }
}
