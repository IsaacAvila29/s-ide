//! Coloreado de paréntesis por nivel, como en VSCode. Una consulta de tree-sitter no sabe
//! de niveles, así que se recorre el árbol y se pintan como decoraciones encima.

use std::ops::Range;

use tree_sitter::{Language, Parser};

/// Archivos más grandes se quedan sin colores por nivel para no frenar al teclear.
const MAX_BYTES: usize = 512 * 1024;

fn grammar(language: &str) -> Option<Language> {
    match language {
        "tsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        "typescript" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "javascript" => Some(tree_sitter_javascript::LANGUAGE.into()),
        _ => None,
    }
}

/// Cada paréntesis, corchete, llave o `<>` de tipos, con su nivel (el primero es 0).
/// Los que están dentro de cadenas y comentarios no cuentan.
pub fn levels(language: &str, text: &str) -> Vec<(Range<usize>, usize)> {
    let mut found = Vec::new();
    if text.len() > MAX_BYTES {
        return found;
    }
    let mut parser = Parser::new();
    let Some(grammar) = grammar(language) else { return found };
    if parser.set_language(&grammar).is_err() {
        return found;
    }
    let Some(tree) = parser.parse(text, None) else { return found };
    let mut cursor = tree.walk();
    let mut depth = 0usize;
    loop {
        let node = cursor.node();
        if !node.is_named() && !node.is_missing() {
            let in_types = || {
                node.parent().is_some_and(|parent| {
                    matches!(parent.kind(), "type_arguments" | "type_parameters")
                })
            };
            let opens = match node.kind() {
                "(" | "[" | "{" | "${" => Some(true),
                ")" | "]" | "}" => Some(false),
                "<" if in_types() => Some(true),
                ">" if in_types() => Some(false),
                _ => None,
            };
            match opens {
                Some(true) => {
                    found.push((node.byte_range(), depth));
                    depth += 1;
                }
                Some(false) => {
                    depth = depth.saturating_sub(1);
                    found.push((node.byte_range(), depth));
                }
                None => {}
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_brackets_by_depth_skipping_strings_and_tags() {
        let source = "f({ a: \"(\" }); let p: Pick<A>; <b/>;";
        let found: Vec<(&str, usize)> =
            levels("tsx", source).into_iter().map(|(r, d)| (&source[r], d)).collect();
        assert_eq!(found, [("(", 0), ("{", 1), ("}", 1), (")", 0), ("<", 0), (">", 0)]);
        assert!(levels("rust", "()").is_empty());
    }
}
