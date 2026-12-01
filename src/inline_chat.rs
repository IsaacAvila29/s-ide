//! Chat en línea (Cmd+I): textos que se le envían a Claude y limpieza de su respuesta.

use std::ops::Range;

/// Cuánto archivo se envía a cada lado de la selección, como contexto.
const CONTEXT_BYTES: usize = 12_000;

/// Modelo para el chat en línea: `SIDE_CLAUDE_MODEL`, o Sonnet.
pub fn model() -> String {
    std::env::var("SIDE_CLAUDE_MODEL").unwrap_or_else(|_| "sonnet".to_string())
}

pub const SYSTEM_PROMPT: &str = "\
Eres el motor de edición en línea de un editor de código. Recibes un archivo con una región \
marcada y una instrucción del usuario. Responde ÚNICAMENTE con el texto que debe reemplazar \
la región marcada: sin explicaciones, sin comentarios sobre lo que hiciste y sin bloques de \
código Markdown (nada de ```). Conserva la sangría y el estilo del archivo. No repitas el \
código que está fuera de la región marcada.";

fn floor_boundary(text: &str, mut index: usize) -> usize {
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn ceil_boundary(text: &str, mut index: usize) -> usize {
    while !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Mensaje para Claude: el archivo (recortado alrededor de la selección si es largo) con
/// la región marcada, y la instrucción.
pub fn build_prompt(path: &str, text: &str, selection: &Range<usize>, instruction: &str) -> String {
    let start = floor_boundary(text, selection.start.saturating_sub(CONTEXT_BYTES));
    let end = ceil_boundary(text, (selection.end + CONTEXT_BYTES).min(text.len()));
    let before = &text[start..selection.start];
    let selected = &text[selection.clone()];
    let after = &text[selection.end..end];

    let region = if selected.is_empty() {
        "<cursor/>".to_string()
    } else {
        format!("<seleccion>{selected}</seleccion>")
    };
    let task = if selected.is_empty() {
        "No hay texto seleccionado: responde con el texto que hay que insertar en <cursor/>."
    } else {
        "Responde con el texto que reemplaza lo que está dentro de <seleccion>."
    };
    let truncated = if start > 0 || end < text.len() {
        " (fragmento: el archivo continúa antes y/o después)"
    } else {
        ""
    };

    format!(
        "Archivo: {path}{truncated}\n\n<archivo>\n{before}{region}{after}\n</archivo>\n\n\
         Instrucción: {instruction}\n\n{task}"
    )
}

/// Quita el bloque Markdown si, pese a las instrucciones, la respuesta viene envuelta en uno.
pub fn clean_reply(reply: &str) -> String {
    let trimmed = reply.trim_matches('\n');
    let Some(rest) = trimmed.trim_start().strip_prefix("```") else {
        return trimmed.to_string();
    };
    let Some(body_start) = rest.find('\n') else { return trimmed.to_string() };
    let body = &rest[body_start + 1..];
    match body.trim_end().strip_suffix("```") {
        Some(inner) => inner.strip_suffix('\n').unwrap_or(inner).to_string(),
        None => trimmed.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_the_selection_inside_the_file() {
        let prompt = build_prompt("src/a.rs", "let a = 1;\nlet b = 2;\n", &(11..21), "renombra b");
        assert!(prompt.starts_with("Archivo: src/a.rs\n"));
        assert!(prompt.contains("let a = 1;\n<seleccion>let b = 2;</seleccion>\n"));
        assert!(prompt.contains("Instrucción: renombra b"));
        assert!(prompt.contains("reemplaza lo que está dentro de <seleccion>"));
    }

    #[test]
    fn marks_the_cursor_when_nothing_is_selected() {
        let prompt = build_prompt("a.py", "x = 1\n", &(6..6), "añade y");
        assert!(prompt.contains("x = 1\n<cursor/>\n</archivo>"));
        assert!(prompt.contains("insertar en <cursor/>"));
    }

    #[test]
    fn trims_long_files_around_the_selection_on_char_boundaries() {
        let text = "ñ".repeat(20_000); // 2 bytes por carácter
        let prompt = build_prompt("largo.txt", &text, &(20_000..20_002), "x");
        assert!(prompt.contains("(fragmento:"));
        assert!(prompt.len() < 2 * CONTEXT_BYTES + 600);
    }

    #[test]
    fn unwraps_markdown_fences_only_when_present() {
        assert_eq!(clean_reply("```rust\nlet a = 1;\n```"), "let a = 1;");
        assert_eq!(clean_reply("\n```\n  a\n  b\n```\n"), "  a\n  b");
        assert_eq!(clean_reply("    let a = 1;\n"), "    let a = 1;");
        assert_eq!(clean_reply("usa ``` aquí"), "usa ``` aquí");
    }
}
