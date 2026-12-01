//! Resaltado de sintaxis que corrige al de `gpui-kit`.
//!
//! `gpui-kit` resalta `.tsx` solo con la consulta propia de TypeScript del paquete
//! `tree-sitter-typescript`, que da por hecho que se le suma la de JavaScript: sin ella
//! funciones, cadenas y variables salían sin color. Y ninguna de sus consultas de
//! JavaScript o TypeScript trae reglas para JSX. Aquí se registran consultas completas:
//! las de `gpui-kit` (copiadas de `gpui-component`, licencia Apache-2.0) más las de JSX.

use gpui_kit::component::highlighter::{LanguageConfig, LanguageRegistry};

const TYPESCRIPT: &str = include_str!("typescript.scm");
const JAVASCRIPT: &str = include_str!("javascript.scm");
const INJECTIONS: &str = include_str!("injections.scm");
const JSX: &str = include_str!("jsx.scm");

/// Lenguajes que pueden ir incrustados (CSS o HTML en plantillas, JSDoc...).
fn injection_languages() -> Vec<gpui::SharedString> {
    ["jsdoc", "json", "css", "html", "sql", "typescript", "javascript", "tsx", "yaml", "graphql"]
        .map(Into::into)
        .to_vec()
}

fn tsx_query() -> String {
    format!("{TYPESCRIPT}\n{JSX}")
}

fn jsx_query() -> String {
    format!("{JAVASCRIPT}\n{JSX}")
}

/// Registra las consultas corregidas. Va antes de abrir ningún editor.
pub fn init() {
    let registry = LanguageRegistry::singleton();
    registry.register(
        "tsx",
        &LanguageConfig::new(
            "tsx",
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            injection_languages(),
            &tsx_query(),
            INJECTIONS,
            tree_sitter_typescript::LOCALS_QUERY,
        ),
    );
    // `.js` y `.jsx` usan la gramática de JavaScript, que ya entiende JSX.
    registry.register(
        "javascript",
        &LanguageConfig::new(
            "javascript",
            tree_sitter_javascript::LANGUAGE.into(),
            injection_languages(),
            &jsx_query(),
            INJECTIONS,
            tree_sitter_javascript::LOCALS_QUERY,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

    /// Una consulta con un nodo que la gramática no tiene no compila, y entonces el
    /// archivo entero se queda sin color: se comprueba contra la gramática real.
    #[test]
    fn queries_compile_against_their_grammars() {
        let tsx: Language = tree_sitter_typescript::LANGUAGE_TSX.into();
        let js: Language = tree_sitter_javascript::LANGUAGE.into();
        Query::new(&tsx, &tsx_query()).unwrap();
        Query::new(&tsx, INJECTIONS).unwrap();
        Query::new(&js, &jsx_query()).unwrap();
        Query::new(&js, INJECTIONS).unwrap();
    }

    /// Capturas de cada texto en un componente React pequeño.
    fn captures(source: &str) -> Vec<(String, String)> {
        let language: Language = tree_sitter_typescript::LANGUAGE_TSX.into();
        let mut parser = Parser::new();
        parser.set_language(&language).unwrap();
        let tree = parser.parse(source, None).unwrap();
        let query = Query::new(&language, &tsx_query()).unwrap();
        let mut cursor = QueryCursor::new();
        let mut found = Vec::new();
        let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
        while let Some(found_match) = matches.next() {
            for capture in found_match.captures {
                let text = capture.node.utf8_text(source.as_bytes()).unwrap().to_string();
                found.push((text, query.capture_names()[capture.index as usize].to_string()));
            }
        }
        found
    }

    #[test]
    fn react_components_get_colors() {
        let source = r#"import { useState } from "react";
export function Contador({ inicial }: { inicial: number }) {
  const [n, setN] = useState(inicial);
  return <div className="caja"><Boton onClick={() => setN(n + 1)}>{n}</Boton></div>;
}
"#;
        let found = captures(source);
        let has = |text: &str, capture: &str| {
            found.iter().any(|(t, c)| t == text && c.starts_with(capture))
        };
        assert!(has("\"react\"", "string"), "{found:?}");
        assert!(has("Contador", "function"), "{found:?}");
        assert!(has("useState", "function"), "{found:?}");
        assert!(has("const", "keyword"), "{found:?}");
        assert!(has("div", "tag"), "{found:?}");
        assert!(has("Boton", "type"), "{found:?}");
        assert!(has("className", "attribute"), "{found:?}");
        assert!(has("number", "type"), "{found:?}");
    }
}
