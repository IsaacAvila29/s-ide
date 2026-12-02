//! Vista de una terminal: pinta la rejilla y traduce teclado y ratón.

use std::{ops::Range, path::PathBuf};

use alacritty_terminal::{
    event::Event as PtyEvent,
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point as GridPoint, Side},
    selection::{Selection, SelectionType},
    term::{TermMode, cell::Flags},
    vte::ansi::CursorShape,
};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, ContentMask, Entity, EventEmitter, FocusHandle,
    Focusable, Font, FontStyle, FontWeight, Hsla, InputHandler, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point,
    Render, ScrollEvent, ShapedLine, SharedString, StrikethroughStyle, Styled, Task,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, font, outline,
    point, px, size,
};

use super::{
    keys,
    pty::{GridSize, Pty},
    theme,
};
use crate::keymap::{Copy, Paste};

const LINE_HEIGHT: f32 = 18.0;
const PADDING: f32 = 6.0;

pub enum TerminalEvent {
    TitleChanged,
    Exited,
}

pub struct TerminalView {
    pty: Pty,
    focus: FocusHandle,
    title: SharedString,
    exited: bool,
    /// Origen de la rejilla y tamaño de celda del último pintado, para ubicar el ratón.
    layout: Option<(Point<Pixels>, gpui::Size<Pixels>)>,
    /// Desplazamiento de rueda acumulado que aún no llega a una línea entera.
    scroll_remainder: f32,
    selecting: bool,
    _events: Task<()>,
    _focus_changes: [gpui::Subscription; 2],
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalView {
    /// Lanza un shell en `cwd` y crea su vista.
    pub fn open(
        cwd: Option<PathBuf>,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<Entity<Self>> {
        let (pty, events) = Pty::spawn(cwd)?;
        Ok(cx.new(|cx| Self::new(pty, events, window, cx)))
    }

    fn new(
        pty: Pty,
        events: async_channel::Receiver<PtyEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn(async move |this, cx| {
            while let Ok(first) = events.recv().await {
                let mut batch = vec![first];
                while let Ok(event) = events.try_recv() {
                    batch.push(event);
                }
                let alive = this.update(cx, |this, cx| {
                    for event in batch {
                        this.handle_pty_event(event, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        // El cursor se pinta lleno con foco y hueco sin él: hay que repintar al cambiar.
        let focus = cx.focus_handle();
        let focus_changes = [
            cx.on_focus(&focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&focus, window, |_, _, cx| cx.notify()),
        ];
        Self {
            pty,
            focus,
            title: "zsh".into(),
            exited: false,
            layout: None,
            scroll_remainder: 0.0,
            selecting: false,
            _events: task,
            _focus_changes: focus_changes,
        }
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn mode(&self) -> TermMode {
        *self.pty.term.lock().mode()
    }

    fn handle_pty_event(&mut self, event: PtyEvent, cx: &mut Context<Self>) {
        match event {
            PtyEvent::Wakeup | PtyEvent::CursorBlinkingChange | PtyEvent::MouseCursorDirty => {
                cx.notify()
            }
            PtyEvent::PtyWrite(text) => self.pty.write(text.into_bytes()),
            PtyEvent::Title(title) => {
                self.title = title.into();
                cx.emit(TerminalEvent::TitleChanged);
                cx.notify();
            }
            PtyEvent::ResetTitle => {
                self.title = "zsh".into();
                cx.emit(TerminalEvent::TitleChanged);
                cx.notify();
            }
            PtyEvent::ClipboardStore(_, text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text))
            }
            PtyEvent::ClipboardLoad(_, format) => {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                self.pty.write(format(&text.unwrap_or_default()).into_bytes());
            }
            PtyEvent::ColorRequest(index, format) => {
                let color = theme::by_index(index, self.pty.term.lock().colors());
                self.pty.write(format(color).into_bytes());
            }
            PtyEvent::TextAreaSizeRequest(format) => {
                self.pty.write(format(self.pty.size().into()).into_bytes());
            }
            PtyEvent::ChildExit(_) | PtyEvent::Exit => {
                if !self.exited {
                    self.exited = true;
                    cx.emit(TerminalEvent::Exited);
                }
            }
            PtyEvent::Bell => {}
        }
    }

    /// Escribe en el shell lo que el usuario tecleó o pegó y vuelve al final del historial.
    fn send_input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        {
            let mut term = self.pty.term.lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.pty.write(bytes);
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(bytes) = keys::to_bytes(&event.keystroke, self.mode()) {
            self.send_input(bytes, cx);
            cx.stop_propagation();
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.pty.term.lock().selection_to_string();
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let bytes = keys::paste_bytes(&text, self.mode());
            self.send_input(bytes, cx);
        }
    }

    /// Celda de la rejilla bajo una posición de ventana, y en qué mitad de la celda cae.
    fn grid_point(&self, position: Point<Pixels>) -> Option<(GridPoint, Side)> {
        let (origin, cell) = self.layout?;
        let size = self.pty.size();
        let x = f32::from(position.x - origin.x) / f32::from(cell.width);
        let y = f32::from(position.y - origin.y) / f32::from(cell.height);
        let col = (x.max(0.0) as usize).min(size.cols.saturating_sub(1));
        let row = (y.max(0.0) as usize).min(size.lines.saturating_sub(1));
        let side = if x.fract() < 0.5 { Side::Left } else { Side::Right };
        let offset = self.pty.term.lock().grid().display_offset();
        Some((GridPoint::new(Line(row as i32 - offset as i32), Column(col)), side))
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some((point, side)) = self.grid_point(event.position) else { return };
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.pty.term.lock().selection = Some(Selection::new(kind, point, side));
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let Some((point, side)) = self.grid_point(event.position) else { return };
        if let Some(selection) = self.pty.term.lock().selection.as_mut() {
            selection.update(point, side);
        }
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = f32::from(event.delta.pixel_delta(px(LINE_HEIGHT)).y);
        self.scroll_remainder += delta / LINE_HEIGHT;
        let lines = self.scroll_remainder.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_remainder -= lines as f32;

        let mode = self.mode();
        if mode.intersects(TermMode::MOUSE_MODE) && mode.contains(TermMode::SGR_MOUSE) {
            // El programa pidió el ratón: se le informa la rueda como eventos SGR.
            let (point, _) = self
                .grid_point(event.position)
                .unwrap_or((GridPoint::new(Line(0), Column(0)), Side::Left));
            let button = if lines > 0 { 64 } else { 65 };
            let report = format!("\x1b[<{};{};{}M", button, point.column.0 + 1, point.line.0 + 1);
            self.pty.write(report.repeat(lines.unsigned_abs() as usize).into_bytes());
        } else if mode.contains(TermMode::ALT_SCREEN) {
            // Pantalla alterna sin ratón (less, vim): la rueda mueve el cursor.
            let app_cursor = mode.contains(TermMode::APP_CURSOR);
            let key: &[u8] = match (lines > 0, app_cursor) {
                (true, false) => b"\x1b[A",
                (true, true) => b"\x1bOA",
                (false, false) => b"\x1b[B",
                (false, true) => b"\x1bOB",
            };
            self.pty.write(key.repeat(lines.unsigned_abs() as usize));
        } else {
            self.pty.term.lock().scroll_display(Scroll::Delta(lines));
            cx.notify();
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prepaint_view = cx.entity();
        let paint_view = cx.entity();

        div()
            .size_full()
            .bg(theme::hex(theme::background()))
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                canvas(
                    move |bounds, window, cx| build_frame(&prepaint_view, bounds, window, cx),
                    move |bounds, frame, window, cx| {
                        paint_frame(&paint_view, bounds, frame, window, cx)
                    },
                )
                .size_full(),
            )
    }
}

/// Tramo de celdas contiguas de una fila que comparten estilo.
struct Span {
    row: usize,
    col: usize,
    text: String,
    style: SpanStyle,
}

#[derive(Clone, Copy, PartialEq)]
struct SpanStyle {
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

struct BackgroundRect {
    row: usize,
    cols: Range<usize>,
    color: Hsla,
}

/// Carácter de bloque (U+2580–U+259F) pintado como rectángulos que llenan la celda.
struct BlockMark {
    row: usize,
    col: usize,
    color: Hsla,
    rects: Vec<CellRect>,
}

/// Rectángulo dentro de una celda, en fracciones de su ancho y alto.
#[derive(Debug, PartialEq, Clone, Copy)]
struct CellRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const fn rect(x: f32, y: f32, w: f32, h: f32) -> CellRect {
    CellRect { x, y, w, h }
}

/// Los elementos de bloque se dibujan a mano, como en Alacritty o VSCode: con la fuente
/// el glifo es más bajo que la línea y quedan huecos entre filas (los logos en arte de
/// bloques, como el de Claude Code, se ven cortados). Devuelve los rectángulos y la
/// opacidad (las sombras ░▒▓ son el bloque lleno con transparencia).
fn block_element(ch: char) -> Option<(Vec<CellRect>, f32)> {
    const UL: CellRect = rect(0.0, 0.0, 0.5, 0.5);
    const UR: CellRect = rect(0.5, 0.0, 0.5, 0.5);
    const LL: CellRect = rect(0.0, 0.5, 0.5, 0.5);
    const LR: CellRect = rect(0.5, 0.5, 0.5, 0.5);
    const FULL: CellRect = rect(0.0, 0.0, 1.0, 1.0);
    let eighths = |n: u32| n as f32 / 8.0;
    let rects = match ch {
        '▀' => vec![rect(0.0, 0.0, 1.0, 0.5)],
        // ▁▂▃▄▅▆▇: mitad inferior en octavos.
        '\u{2581}'..='\u{2587}' => {
            let h = eighths(ch as u32 - 0x2580);
            vec![rect(0.0, 1.0 - h, 1.0, h)]
        }
        '█' => vec![FULL],
        // ▉▊▋▌▍▎▏: mitad izquierda, de 7/8 a 1/8.
        '\u{2589}'..='\u{258F}' => vec![rect(0.0, 0.0, eighths(0x2590 - ch as u32), 1.0)],
        '▐' => vec![rect(0.5, 0.0, 0.5, 1.0)],
        '░' => return Some((vec![FULL], 0.25)),
        '▒' => return Some((vec![FULL], 0.5)),
        '▓' => return Some((vec![FULL], 0.75)),
        '▔' => vec![rect(0.0, 0.0, 1.0, 0.125)],
        '▕' => vec![rect(0.875, 0.0, 0.125, 1.0)],
        '▖' => vec![LL],
        '▗' => vec![LR],
        '▘' => vec![UL],
        '▙' => vec![UL, LL, LR],
        '▚' => vec![UL, LR],
        '▛' => vec![UL, UR, LL],
        '▜' => vec![UL, UR, LR],
        '▝' => vec![UR],
        '▞' => vec![UR, LL],
        '▟' => vec![UR, LL, LR],
        _ => return None,
    };
    Some((rects, 1.0))
}

struct CursorMark {
    row: usize,
    col: usize,
    shape: CursorShape,
}

/// Todo lo necesario para pintar un fotograma, ya sin el candado de la terminal.
struct Frame {
    origin: Point<Pixels>,
    cell: gpui::Size<Pixels>,
    backgrounds: Vec<BackgroundRect>,
    blocks: Vec<BlockMark>,
    lines: Vec<(usize, usize, ShapedLine)>,
    cursor: Option<CursorMark>,
    focused: bool,
}

fn build_frame(
    view: &Entity<TerminalView>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Frame {
    let base_font = font(crate::palette::mono_font());
    let font_size = px(crate::palette::mono_size());
    let text_system = window.text_system().clone();
    let font_id = text_system.resolve_font(&base_font);
    let cell_width = text_system.em_advance(font_id, font_size).unwrap_or(font_size * 0.6);
    let cell = size(cell_width, px(LINE_HEIGHT));
    let origin = bounds.origin + point(px(PADDING), px(PADDING));

    let usable_width = f32::from(bounds.size.width) - PADDING * 2.0;
    let usable_height = f32::from(bounds.size.height) - PADDING * 2.0;
    let grid = GridSize {
        cols: ((usable_width / f32::from(cell.width)) as usize).max(2),
        lines: ((usable_height / LINE_HEIGHT) as usize).max(1),
        cell_width: f32::from(cell.width),
        cell_height: LINE_HEIGHT,
    };

    let focused = view.read(cx).focus.is_focused(window);
    let term = view.update(cx, |this, _| {
        this.pty.resize(grid);
        this.layout = Some((origin, cell));
        this.pty.term.clone()
    });

    let default_bg = theme::hex(theme::background());
    let selection_bg = theme::hex(theme::selection());
    let cursor_color = theme::hex(theme::cursor());

    let mut spans: Vec<Span> = Vec::new();
    let mut backgrounds: Vec<BackgroundRect> = Vec::new();
    let mut blocks: Vec<BlockMark> = Vec::new();
    let cursor;

    {
        let term = term.lock();
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let show_cursor = content.mode.contains(TermMode::SHOW_CURSOR);

        let cursor_row = content.cursor.point.line.0 + offset;
        cursor = (show_cursor
            && content.cursor.shape != CursorShape::Hidden
            && cursor_row >= 0
            && (cursor_row as usize) < term.screen_lines())
        .then(|| CursorMark {
            row: cursor_row as usize,
            col: content.cursor.point.column.0,
            shape: content.cursor.shape,
        });
        let block_cursor = cursor
            .as_ref()
            .filter(|mark| focused && mark.shape == CursorShape::Block)
            .map(|mark| (mark.row, mark.col));

        let mut open: Option<Span> = None;

        for indexed in content.display_iter {
            let cell_ref = indexed.cell;
            let flags = cell_ref.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let row = (indexed.point.line.0 + offset) as usize;
            let col = indexed.point.column.0;
            let width = if flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };

            let mut fg = theme::to_hsla(
                theme::resolve(cell_ref.fg, content.colors),
                flags.contains(Flags::DIM),
            );
            let mut bg = theme::to_hsla(theme::resolve(cell_ref.bg, content.colors), false);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if content.selection.is_some_and(|range| range.contains(indexed.point)) {
                bg = selection_bg;
            }
            if block_cursor == Some((row, col)) {
                bg = cursor_color;
                fg = default_bg;
            }

            if bg != default_bg {
                match backgrounds.last_mut() {
                    Some(last) if last.row == row && last.cols.end == col && last.color == bg => {
                        last.cols.end = col + width;
                    }
                    _ => backgrounds.push(BackgroundRect { row, cols: col..col + width, color: bg }),
                }
            }

            let style = SpanStyle {
                color: fg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                strikeout: flags.contains(Flags::STRIKEOUT),
            };
            let ch = if flags.contains(Flags::HIDDEN) { ' ' } else { cell_ref.c };
            let blank = ch == ' ' && !style.underline && !style.strikeout;

            if let Some((rects, alpha)) = block_element(ch) {
                if let Some(span) = open.take() {
                    spans.push(span);
                }
                blocks.push(BlockMark { row, col, color: fg.opacity(alpha), rects });
                continue;
            }

            // Un tramo continúa mientras siga en la misma fila, sea contiguo y no cambie
            // de estilo. Tras un carácter no ASCII se corta, para que una fuente de
            // respaldo con otro ancho no descuadre el resto de la fila.
            let continues = open.as_ref().is_some_and(|span| {
                span.row == row
                    && span.style == style
                    && span.col + span.text.chars().count() == col
                    && span.text.is_ascii()
            });
            if !continues {
                if let Some(span) = open.take() {
                    spans.push(span);
                }
                if blank {
                    continue;
                }
                open = Some(Span { row, col, text: String::new(), style });
            }
            if let Some(span) = open.as_mut() {
                span.text.push(ch);
                if let Some(extra) = cell_ref.zerowidth() {
                    span.text.extend(extra);
                }
            }
        }
        if let Some(span) = open.take() {
            spans.push(span);
        }
    }

    let lines = spans
        .into_iter()
        .filter_map(|span| {
            let text = span.text.trim_end_matches(' ');
            if text.is_empty() {
                return None;
            }
            let mut run_font: Font = base_font.clone();
            if span.style.bold {
                run_font.weight = FontWeight::BOLD;
            }
            if span.style.italic {
                run_font.style = FontStyle::Italic;
            }
            let run = TextRun {
                len: text.len(),
                font: run_font,
                color: span.style.color,
                background_color: None,
                underline: span.style.underline.then(|| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(span.style.color),
                    wavy: false,
                }),
                strikethrough: span.style.strikeout.then(|| StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(span.style.color),
                }),
            };
            let shaped = text_system.shape_line(text.to_string().into(), font_size, &[run], None);
            Some((span.row, span.col, shaped))
        })
        .collect();

    Frame { origin, cell, backgrounds, blocks, lines, cursor, focused }
}

fn paint_frame(
    view: &Entity<TerminalView>,
    bounds: Bounds<Pixels>,
    frame: Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let cell = frame.cell;
    let cell_origin = |row: usize, col: usize| {
        frame.origin + point(cell.width * col as f32, cell.height * row as f32)
    };

    let cursor_bounds = frame
        .cursor
        .as_ref()
        .map(|mark| Bounds::new(cell_origin(mark.row, mark.col), cell));

    let focus = view.read(cx).focus.clone();
    window.handle_input(
        &focus,
        TerminalInput { view: view.clone(), cursor_bounds },
        cx,
    );

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for rect in &frame.backgrounds {
            let rect_bounds = Bounds::new(
                cell_origin(rect.row, rect.cols.start),
                size(cell.width * rect.cols.len() as f32, cell.height),
            );
            window.paint_quad(fill(rect_bounds, rect.color));
        }

        // Bordes ajustados a píxeles del dispositivo: bloques contiguos no dejan costuras.
        let scale = window.scale_factor();
        let snap = |value: Pixels| px((f32::from(value) * scale).round() / scale);
        for block in &frame.blocks {
            let origin = cell_origin(block.row, block.col);
            for part in &block.rects {
                let left = snap(origin.x + cell.width * part.x);
                let top = snap(origin.y + cell.height * part.y);
                let right = snap(origin.x + cell.width * (part.x + part.w));
                let bottom = snap(origin.y + cell.height * (part.y + part.h));
                let bounds = Bounds::new(point(left, top), size(right - left, bottom - top));
                window.paint_quad(fill(bounds, block.color));
            }
        }

        for (row, col, line) in &frame.lines {
            let _ = line.paint(
                cell_origin(*row, *col),
                cell.height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }

        if let (Some(mark), Some(mark_bounds)) = (&frame.cursor, cursor_bounds) {
            let color = theme::hex(theme::cursor());
            match mark.shape {
                // El bloque con foco ya se pintó como fondo de su celda.
                CursorShape::Block if frame.focused => {}
                CursorShape::Block | CursorShape::HollowBlock => {
                    window.paint_quad(outline(mark_bounds, color, gpui::BorderStyle::Solid));
                }
                CursorShape::Beam => {
                    let bar = Bounds::new(mark_bounds.origin, size(px(2.0), cell.height));
                    window.paint_quad(fill(bar, color));
                }
                CursorShape::Underline => {
                    let origin = mark_bounds.origin + point(px(0.0), cell.height - px(2.0));
                    window.paint_quad(fill(Bounds::new(origin, size(cell.width, px(2.0))), color));
                }
                CursorShape::Hidden => {}
            }
        }
    });
}

/// Recibe el texto ya compuesto por macOS (acentos, Option, emoji, IME).
struct TerminalInput {
    view: Entity<TerminalView>,
    cursor_bounds: Option<Bounds<Pixels>>,
}

impl InputHandler for TerminalInput {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut App,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&mut self, _: &mut Window, _: &mut App) -> Option<Range<usize>> {
        None
    }

    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<String> {
        None
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut App,
    ) {
        if text.is_empty() {
            return;
        }
        let bytes = text.as_bytes().to_vec();
        self.view.update(cx, |this, cx| this.send_input(bytes, cx));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) {
        // Texto a medio componer (p. ej. la tilde suelta antes de la vocal): se espera
        // al carácter final, que llega por `replace_text_in_range`.
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut App) {}

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.cursor_bounds
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_block_elements_as_cell_rects() {
        assert_eq!(block_element('█'), Some((vec![rect(0.0, 0.0, 1.0, 1.0)], 1.0)));
        assert_eq!(block_element('▐'), Some((vec![rect(0.5, 0.0, 0.5, 1.0)], 1.0)));
        assert_eq!(block_element('▄'), Some((vec![rect(0.0, 0.5, 1.0, 0.5)], 1.0)));
        assert_eq!(block_element('▌'), Some((vec![rect(0.0, 0.0, 0.5, 1.0)], 1.0)));
        assert_eq!(block_element('▏'), Some((vec![rect(0.0, 0.0, 0.125, 1.0)], 1.0)));
        assert_eq!(block_element('▁'), Some((vec![rect(0.0, 0.875, 1.0, 0.125)], 1.0)));
        assert_eq!(block_element('▛').map(|(rects, _)| rects.len()), Some(3));
        assert_eq!(block_element('▒').map(|(_, alpha)| alpha), Some(0.5));
        assert_eq!(block_element('a'), None);
        assert_eq!(block_element('─'), None);
    }
}
