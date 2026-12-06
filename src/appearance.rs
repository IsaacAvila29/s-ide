//! Aspecto de los componentes de `gpui-kit` (el editor de código, los campos de texto...),
//! al estilo del tema oscuro por defecto de VSCode ("Dark Modern").
//!
//! Los colores de nuestras propias vistas no están aquí: van escritos en cada una,
//! por ejemplo `.bg(rgb(0x252526))` en `statusbar.rs`.

use gpui::{App, px, rgb};
use gpui_kit::component::{Theme, ThemeMode, highlighter::HighlightTheme};

/// Se llama una vez al arrancar, desde `main.rs`.
pub fn init(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let highlight = highlight_theme();
    Theme::update(cx, |theme| {
        theme.font_family = ".SystemUIFont".into();
        theme.font_size = px(13.0);
        theme.mono_font_family = "Menlo".into();
        theme.mono_font_size = px(13.0);
        theme.colors.background = rgb(0x1f1f1f).into();
        theme.colors.foreground = rgb(0xcccccc).into();
        theme.colors.border = rgb(0x2b2b2b).into();
        theme.colors.selection = rgb(0x264f78).into();
        theme.colors.caret = rgb(0xcccccc).into();
        theme.colors.muted_foreground = rgb(0x858585).into();
        if let Some(highlight) = highlight {
            theme.highlight_theme = highlight;
        }
    });
}

/// Colores del editor y del resaltado de sintaxis, en el formato JSON que entiende
/// `gpui-kit` (el de los temas de Zed). Son los de VSCode.
fn highlight_json() -> serde_json::Value {
    serde_json::json!({
        "name": "Oscuro",
        "appearance": "dark",
        "style": {
            "editor.background": "#1f1f1f",
            "editor.foreground": "#cccccc",
            "editor.active_line.background": "#2a2a2a",
            "editor.line_number": "#6e7681",
            "editor.active_line_number": "#cccccc",
            "editor.gutter.background": "#1f1f1f",
            // Color del texto fantasma de las sugerencias.
            "predictive": "#858585",
            "syntax": {
                // `variant` son las palabras de control y `primary` los signos de etiquetas JSX.
                "variant": { "color": "#c586c0" },
                "primary": { "color": "#808080" },
                "keyword": { "color": "#569cd6" },
                "boolean": { "color": "#569cd6" },
                "type": { "color": "#4ec9b0" },
                "constructor": { "color": "#4ec9b0" },
                "tag": { "color": "#569cd6" },
                "comment": { "color": "#6a9955" },
                "comment.doc": { "color": "#6a9955" },
                "string": { "color": "#ce9178" },
                "string.escape": { "color": "#d7ba7d" },
                "string.regex": { "color": "#d16969" },
                "string.special": { "color": "#ce9178" },
                "number": { "color": "#b5cea8" },
                "constant": { "color": "#4fc1ff" },
                "preproc": { "color": "#c586c0" },
                "attribute": { "color": "#9cdcfe" },
                "operator": { "color": "#d4d4d4" },
                "function": { "color": "#dcdcaa" },
                "property": { "color": "#9cdcfe" },
                "variable": { "color": "#9cdcfe" },
                "variable.special": { "color": "#569cd6" },
                "punctuation": { "color": "#cccccc" },
                "title": { "color": "#569cd6", "font_weight": 700 },
                "link_uri": { "color": "#3794ff" },
                "link_text": { "color": "#ce9178" }
            }
        }
    })
}

fn highlight_theme() -> Option<std::sync::Arc<HighlightTheme>> {
    serde_json::from_value::<HighlightTheme>(highlight_json()).ok().map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_theme_is_valid() {
        let theme = highlight_theme().expect("el JSON del resaltado no se pudo interpretar");
        assert!(theme.style.syntax.keyword.is_some());
        assert!(theme.style.editor_background.is_some());
    }
}
