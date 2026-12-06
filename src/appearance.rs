//! Aspecto de los componentes de `gpui-kit` (el editor de código, los campos de texto...),
//! al estilo de un IDE de Windows XP como Code::Blocks.
//!
//! Los colores de nuestras propias vistas no están aquí: van escritos en cada una,
//! por ejemplo `.bg(rgb(0xece9d8))` en `sidebar.rs`.

use gpui::{App, px, rgb};
use gpui_kit::component::{Theme, ThemeMode, highlighter::HighlightTheme};

/// Se llama una vez al arrancar, desde `main.rs`.
pub fn init(cx: &mut App) {
    Theme::change(ThemeMode::Light, None, cx);
    let highlight = highlight_theme();
    Theme::update(cx, |theme| {
        theme.font_family = "Tahoma".into();
        theme.font_size = px(12.0);
        theme.mono_font_family = "Courier New".into();
        theme.mono_font_size = px(13.0);
        // Esquinas rectas, como en XP.
        theme.radius = px(0.0);
        theme.radius_lg = px(0.0);
        theme.colors.background = rgb(0xffffff).into();
        theme.colors.foreground = rgb(0x000000).into();
        theme.colors.border = rgb(0xaca899).into();
        theme.colors.selection = rgb(0xb5d5ff).into();
        theme.colors.caret = rgb(0x000000).into();
        theme.colors.muted_foreground = rgb(0x6d6d6d).into();
        if let Some(highlight) = highlight {
            theme.highlight_theme = highlight;
        }
    });
}

/// Colores del editor y del resaltado de sintaxis, en el formato JSON que entiende
/// `gpui-kit` (el de los temas de Zed). Son los colores por defecto de Code::Blocks.
fn highlight_json() -> serde_json::Value {
    serde_json::json!({
        "name": "Clásico XP",
        "appearance": "light",
        "style": {
            "editor.background": "#ffffff",
            "editor.foreground": "#000000",
            "editor.active_line.background": "#f4f4ff",
            "editor.line_number": "#808080",
            "editor.active_line_number": "#000000",
            "editor.gutter.background": "#f0f0f0",
            // Color del texto fantasma de las sugerencias.
            "predictive": "#6d6d6d",
            "syntax": {
                // `variant` son las palabras de control y `primary` los signos de etiquetas JSX.
                "variant": { "color": "#0000a0", "font_weight": 700 },
                "primary": { "color": "#000000" },
                "keyword": { "color": "#0000a0", "font_weight": 700 },
                "boolean": { "color": "#0000a0", "font_weight": 700 },
                "type": { "color": "#0000a0" },
                "constructor": { "color": "#0000a0" },
                "tag": { "color": "#0000a0", "font_weight": 700 },
                "comment": { "color": "#a0a0a0" },
                "comment.doc": { "color": "#8080ff" },
                "string": { "color": "#0000ff" },
                "string.escape": { "color": "#0000ff", "font_weight": 700 },
                "string.regex": { "color": "#0000ff" },
                "string.special": { "color": "#0000ff" },
                "number": { "color": "#f000f0" },
                "constant": { "color": "#f000f0" },
                "preproc": { "color": "#00a000" },
                "attribute": { "color": "#00a000" },
                "operator": { "color": "#ff0000" },
                "function": { "color": "#000000" },
                "property": { "color": "#000000" },
                "variable": { "color": "#000000" },
                "variable.special": { "color": "#0000a0" },
                "punctuation": { "color": "#000000" },
                "title": { "color": "#0000a0", "font_weight": 700 },
                "link_uri": { "color": "#0000ff" },
                "link_text": { "color": "#0000a0" }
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
