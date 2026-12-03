//! Temas de la interfaz. Todo color y fuente de la app sale de aquí.
//!
//! Para añadir un tema: una entrada más en `THEMES`.

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{App, Background, Hsla, SharedString, linear_color_stop, linear_gradient, px};
use gpui_kit::component::{Theme, ThemeMode, highlighter::HighlightTheme};

pub struct Tokens {
    pub name: &'static str,
    dark: bool,
    ui_font: &'static str,
    ui_size: f32,
    mono_font: &'static str,
    mono_size: f32,
    editor_bg: u32,
    panel_bg: u32,
    sidebar_bg: u32,
    hover_bg: u32,
    selected_bg: u32,
    border: u32,
    text: u32,
    text_muted: u32,
    accent: u32,
    added: u32,
    removed: u32,
    modified: u32,
    /// Barra de título de cada panel: degradado de `header.0` a `header.1`.
    header: (u32, u32),
    header_text: u32,
    header_bold: bool,
    editor_selection: u32,
    editor_active_line: u32,
    editor_gutter: u32,
    editor_line_number: u32,
    pub terminal_bg: u32,
    pub terminal_fg: u32,
    pub terminal_cursor: u32,
    pub terminal_selection: u32,
    pub terminal_ansi: [u32; 16],
    /// Colores de paréntesis por nivel (se repiten); `None` los deja como el resto.
    brackets: Option<[u32; 3]>,
    /// Colores de sintaxis: (nombre de `gpui-kit`, color, negrita).
    /// `variant` son las palabras de control y `primary` los signos de etiquetas JSX.
    syntax: &'static [(&'static str, u32, bool)],
}

/// IDE de escritorio de la época de Windows XP, al estilo de Code::Blocks.
const CLASSIC: Tokens = Tokens {
    name: "Clásico XP",
    dark: false,
    ui_font: "Tahoma",
    ui_size: 12.0,
    mono_font: "Courier New",
    mono_size: 13.0,
    editor_bg: 0xffffff,
    panel_bg: 0xece9d8,
    sidebar_bg: 0xffffff,
    hover_bg: 0xe0e8f6,
    selected_bg: 0xc1d2ee,
    border: 0xaca899,
    text: 0x000000,
    text_muted: 0x6d6d6d,
    accent: 0x316ac5,
    added: 0x008000,
    removed: 0xc00000,
    modified: 0x9b6a00,
    header: (0x0a246a, 0xa6caf0),
    header_text: 0xffffff,
    header_bold: true,
    editor_selection: 0xb5d5ff,
    editor_active_line: 0xf4f4ff,
    editor_gutter: 0xf0f0f0,
    editor_line_number: 0x808080,
    // Consola tipo cmd.exe. El azul es algo más claro que el VGA para que se lea sobre negro.
    terminal_bg: 0x000000,
    terminal_fg: 0xc0c0c0,
    terminal_cursor: 0xc0c0c0,
    terminal_selection: 0x316ac5,
    terminal_ansi: [
        0x000000, 0xc00000, 0x00a000, 0xa0a000, 0x2a5fd0, 0xa000a0, 0x00a0a0, 0xc0c0c0, 0x808080,
        0xff4040, 0x40ff40, 0xffff40, 0x5c8cff, 0xff40ff, 0x40ffff, 0xffffff,
    ],
    brackets: None,
    // Colores por defecto del editor de Code::Blocks.
    syntax: &[
        ("variant", 0x0000a0, true),
        ("primary", 0x000000, false),
        ("keyword", 0x0000a0, true),
        ("boolean", 0x0000a0, true),
        ("type", 0x0000a0, false),
        ("constructor", 0x0000a0, false),
        ("tag", 0x0000a0, true),
        ("comment", 0xa0a0a0, false),
        ("comment.doc", 0x8080ff, false),
        ("string", 0x0000ff, false),
        ("string.escape", 0x0000ff, true),
        ("string.regex", 0x0000ff, false),
        ("string.special", 0x0000ff, false),
        ("number", 0xf000f0, false),
        ("constant", 0xf000f0, false),
        ("preproc", 0x00a000, false),
        ("attribute", 0x00a000, false),
        ("operator", 0xff0000, false),
        ("function", 0x000000, false),
        ("property", 0x000000, false),
        ("variable", 0x000000, false),
        ("variable.special", 0x0000a0, false),
        ("punctuation", 0x000000, false),
        ("title", 0x0000a0, true),
        ("link_uri", 0x0000ff, false),
        ("link_text", 0x0000a0, false),
    ],
};

/// Tema oscuro por defecto de VSCode ("Dark Modern").
const DARK: Tokens = Tokens {
    name: "Oscuro",
    dark: true,
    ui_font: ".SystemUIFont",
    ui_size: 13.0,
    mono_font: "Menlo",
    mono_size: 13.0,
    editor_bg: 0x1f1f1f,
    panel_bg: 0x252526,
    sidebar_bg: 0x181818,
    hover_bg: 0x2a2d2e,
    selected_bg: 0x37373d,
    border: 0x2b2b2b,
    text: 0xcccccc,
    text_muted: 0x858585,
    accent: 0x0078d4,
    added: 0x73c991,
    removed: 0xf14c4c,
    modified: 0xe2c08d,
    header: (0x181818, 0x181818),
    header_text: 0x858585,
    header_bold: false,
    editor_selection: 0x264f78,
    editor_active_line: 0x2a2a2a,
    editor_gutter: 0x1f1f1f,
    editor_line_number: 0x6e7681,
    terminal_bg: 0x1e1e1e,
    terminal_fg: 0xcccccc,
    terminal_cursor: 0xaeafad,
    terminal_selection: 0x264f78,
    terminal_ansi: [
        0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666,
        0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
    ],
    brackets: Some([0xffd700, 0xda70d6, 0x179fff]),
    syntax: &[
        ("variant", 0xc586c0, false),
        ("primary", 0x808080, false),
        ("keyword", 0x569cd6, false),
        ("boolean", 0x569cd6, false),
        ("type", 0x4ec9b0, false),
        ("constructor", 0x4ec9b0, false),
        ("tag", 0x569cd6, false),
        ("comment", 0x6a9955, false),
        ("comment.doc", 0x6a9955, false),
        ("string", 0xce9178, false),
        ("string.escape", 0xd7ba7d, false),
        ("string.regex", 0xd16969, false),
        ("string.special", 0xce9178, false),
        ("number", 0xb5cea8, false),
        ("constant", 0x4fc1ff, false),
        ("preproc", 0xc586c0, false),
        ("attribute", 0x9cdcfe, false),
        ("operator", 0xd4d4d4, false),
        ("function", 0xdcdcaa, false),
        ("property", 0x9cdcfe, false),
        ("variable", 0x9cdcfe, false),
        ("variable.special", 0x569cd6, false),
        ("punctuation", 0xcccccc, false),
        ("title", 0x569cd6, true),
        ("link_uri", 0x3794ff, false),
        ("link_text", 0xce9178, false),
    ],
};

pub const THEMES: [&Tokens; 2] = [&CLASSIC, &DARK];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn current() -> &'static Tokens {
    THEMES[CURRENT.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

fn store() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(std::path::PathBuf::from(home).join(".config").join("s-ide").join("theme"))
}

/// Índice del tema guardado en `~/.config/s-ide/theme`, o el primero.
pub fn saved() -> usize {
    let name = store().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    THEMES.iter().position(|theme| theme.name == name.trim()).unwrap_or(0)
}

/// Activa un tema: colores propios, los del editor de `gpui-kit`, y lo recuerda.
pub fn apply(index: usize, cx: &mut App) {
    let index = index.min(THEMES.len() - 1);
    CURRENT.store(index, Ordering::Relaxed);
    let tokens = THEMES[index];

    Theme::change(if tokens.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    let highlight = highlight_theme(tokens);
    Theme::update(cx, |theme| {
        theme.font_family = tokens.ui_font.into();
        theme.font_size = px(tokens.ui_size);
        theme.mono_font_family = tokens.mono_font.into();
        theme.mono_font_size = px(tokens.mono_size);
        if !tokens.dark {
            theme.radius = px(0.0);
            theme.radius_lg = px(0.0);
        }
        theme.colors.background = hex(tokens.editor_bg);
        theme.colors.foreground = hex(tokens.text);
        theme.colors.border = hex(tokens.border);
        theme.colors.selection = hex(tokens.editor_selection);
        theme.colors.caret = hex(tokens.text);
        theme.colors.muted_foreground = hex(tokens.text_muted);
        if let Some(highlight) = highlight {
            theme.highlight_theme = highlight;
        }
    });
    cx.refresh_windows();
    crate::keymap::set_menus(cx);

    if let Some(store) = store() {
        if let Some(parent) = store.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(store, tokens.name);
    }
}

fn css(value: u32) -> String {
    format!("#{value:06x}")
}

/// Tema de resaltado en el formato JSON que entiende `gpui-kit` (el de Zed).
fn highlight_json(tokens: &Tokens) -> serde_json::Value {
    let syntax: serde_json::Map<String, serde_json::Value> = tokens
        .syntax
        .iter()
        .map(|(name, color, bold)| {
            let mut style = serde_json::json!({ "color": css(*color) });
            if *bold {
                style["font_weight"] = 700.into();
            }
            (name.to_string(), style)
        })
        .collect();
    serde_json::json!({
        "name": tokens.name,
        "appearance": if tokens.dark { "dark" } else { "light" },
        "style": {
            "editor.background": css(tokens.editor_bg),
            "editor.foreground": css(tokens.text),
            "editor.active_line.background": css(tokens.editor_active_line),
            "editor.line_number": css(tokens.editor_line_number),
            "editor.active_line_number": css(tokens.text),
            "editor.gutter.background": css(tokens.editor_gutter),
            // Color del texto fantasma de las sugerencias.
            "predictive": css(tokens.text_muted),
            "syntax": syntax,
        }
    })
}

fn highlight_theme(tokens: &Tokens) -> Option<std::sync::Arc<HighlightTheme>> {
    serde_json::from_value::<HighlightTheme>(highlight_json(tokens)).ok().map(Into::into)
}

pub fn hex(value: u32) -> Hsla {
    gpui::rgb(value).into()
}

pub fn ui_font() -> SharedString {
    current().ui_font.into()
}
pub fn ui_size() -> f32 {
    current().ui_size
}
pub fn mono_font() -> SharedString {
    current().mono_font.into()
}
pub fn mono_size() -> f32 {
    current().mono_size
}
/// Color de un paréntesis según su nivel, si el tema los colorea.
pub fn bracket_color(depth: usize) -> Option<Hsla> {
    current().brackets.map(|colors| hex(colors[depth % colors.len()]))
}
pub fn editor_bg() -> Hsla {
    hex(current().editor_bg)
}
pub fn panel_bg() -> Hsla {
    hex(current().panel_bg)
}
pub fn sidebar_bg() -> Hsla {
    hex(current().sidebar_bg)
}
pub fn hover_bg() -> Hsla {
    hex(current().hover_bg)
}
pub fn selected_bg() -> Hsla {
    hex(current().selected_bg)
}
pub fn border() -> Hsla {
    hex(current().border)
}
pub fn text() -> Hsla {
    hex(current().text)
}
pub fn text_muted() -> Hsla {
    hex(current().text_muted)
}
pub fn accent() -> Hsla {
    hex(current().accent)
}
pub fn added() -> Hsla {
    hex(current().added)
}
pub fn removed() -> Hsla {
    hex(current().removed)
}
pub fn modified() -> Hsla {
    hex(current().modified)
}
/// Fondo de la barra de título de un panel.
pub fn header_bg() -> Background {
    let (from, to) = current().header;
    linear_gradient(90.0, linear_color_stop(hex(from), 0.0), linear_color_stop(hex(to), 1.0))
}
pub fn header_text() -> Hsla {
    hex(current().header_text)
}
pub fn header_bold() -> bool {
    current().header_bold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_builds_a_valid_highlight_theme() {
        for tokens in THEMES {
            let theme = highlight_theme(tokens)
                .unwrap_or_else(|| panic!("el tema {} no se pudo interpretar", tokens.name));
            assert_eq!(theme.name, tokens.name);
            assert!(theme.style.syntax.keyword.is_some());
            assert!(theme.style.editor_background.is_some());
        }
    }

    #[test]
    fn theme_names_are_unique() {
        let mut names: Vec<_> = THEMES.iter().map(|theme| theme.name).collect();
        names.dedup();
        assert_eq!(names.len(), THEMES.len());
    }
}
