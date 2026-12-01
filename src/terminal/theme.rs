//! Colores de la terminal, según el tema activo.

use alacritty_terminal::{
    term::color::Colors,
    vte::ansi::{Color, NamedColor, Rgb},
};
use gpui::{Hsla, Rgba};

use crate::palette;

pub use crate::palette::hex;

pub fn background() -> u32 {
    palette::current().terminal_bg
}
pub fn foreground() -> u32 {
    palette::current().terminal_fg
}
pub fn cursor() -> u32 {
    palette::current().terminal_cursor
}
pub fn selection() -> u32 {
    palette::current().terminal_selection
}

fn from_hex(value: u32) -> Rgb {
    Rgb { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8 }
}

fn dim(color: Rgb) -> Rgb {
    let scale = |c: u8| (c as f32 * 0.66) as u8;
    Rgb { r: scale(color.r), g: scale(color.g), b: scale(color.b) }
}

/// Color de la paleta xterm de 256 entradas.
fn indexed(index: u8) -> Rgb {
    match index {
        0..=15 => from_hex(palette::current().terminal_ansi[index as usize]),
        16..=231 => {
            let i = index - 16;
            let level = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            Rgb { r: level(i / 36), g: level((i / 6) % 6), b: level(i % 6) }
        }
        _ => {
            let gray = 8 + (index - 232) * 10;
            Rgb { r: gray, g: gray, b: gray }
        }
    }
}

fn named(color: NamedColor) -> Rgb {
    use NamedColor::*;
    match color {
        Foreground | BrightForeground => from_hex(foreground()),
        Background => from_hex(background()),
        Cursor => from_hex(cursor()),
        DimForeground => dim(from_hex(foreground())),
        DimBlack => dim(indexed(0)),
        DimRed => dim(indexed(1)),
        DimGreen => dim(indexed(2)),
        DimYellow => dim(indexed(3)),
        DimBlue => dim(indexed(4)),
        DimMagenta => dim(indexed(5)),
        DimCyan => dim(indexed(6)),
        DimWhite => dim(indexed(7)),
        other => indexed(other as usize as u8),
    }
}

/// Resuelve un color de celda; `overrides` son los que el programa cambió con OSC.
pub fn resolve(color: Color, overrides: &Colors) -> Rgb {
    match color {
        Color::Spec(rgb) => rgb,
        Color::Named(name) => overrides[name as usize].unwrap_or_else(|| named(name)),
        Color::Indexed(index) => overrides[index as usize].unwrap_or_else(|| indexed(index)),
    }
}

/// Color por índice de paleta, para responder a consultas OSC del programa.
pub fn by_index(index: usize, overrides: &Colors) -> Rgb {
    overrides[index].unwrap_or_else(|| match index {
        0..=255 => indexed(index as u8),
        257 => from_hex(background()),
        258 => from_hex(cursor()),
        _ => from_hex(foreground()),
    })
}

pub fn to_hsla(color: Rgb, dimmed: bool) -> Hsla {
    let color = if dimmed { dim(color) } else { color };
    Rgba {
        r: color.r as f32 / 255.0,
        g: color.g as f32 / 255.0,
        b: color.b as f32 / 255.0,
        a: 1.0,
    }
    .into()
}
