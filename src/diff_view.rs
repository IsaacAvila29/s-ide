//! Pestaña de diferencias de un archivo, como el diff en línea de VSCode.

use std::{path::PathBuf, rc::Rc};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, ListHorizontalSizingBehavior, SharedString,
    Window, div, prelude::*, px, uniform_list,
};

use crate::{
    git::{self, DiffLine, DiffLineKind},
    palette,
};

pub enum DiffEvent {
    /// Abrir el archivo en un editor.
    OpenFile(String),
}

pub struct DiffView {
    root: PathBuf,
    path: String,
    /// Cambios en stage (índice contra HEAD) o en la carpeta de trabajo.
    staged: bool,
    untracked: bool,
    lines: Rc<Vec<DiffLine>>,
    error: Option<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<DiffEvent> for DiffView {}

impl Focusable for DiffView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiffView {
    pub fn new(root: PathBuf, path: String, staged: bool, untracked: bool, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            root,
            path,
            staged,
            untracked,
            lines: Rc::new(Vec::new()),
            error: None,
            focus: cx.focus_handle(),
        };
        this.reload(cx);
        this
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn staged(&self) -> bool {
        self.staged
    }

    pub fn untracked(&self) -> bool {
        self.untracked
    }

    /// Identifica la pestaña: el mismo archivo puede tener diff en stage y sin stage.
    pub fn key(&self) -> String {
        format!("diff:{}:{}", if self.staged { "index" } else { "work" }, self.path)
    }

    pub fn title(&self) -> String {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        match self.staged {
            true => format!("{name} (stage)"),
            false => format!("{name} (cambios)"),
        }
    }

    /// Vuelve a calcular el diff (tras guardar, hacer stage o al refrescar).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        // Un archivo que se añadió al índice deja de ser "sin seguimiento".
        let untracked = self.untracked && !self.staged;
        match git::file_diff(&self.root, &self.path, self.staged, untracked) {
            Ok(lines) => {
                if *self.lines != lines || self.error.is_some() {
                    self.lines = Rc::new(lines);
                    self.error = None;
                    cx.notify();
                }
            }
            Err(error) => {
                self.error = Some(error.to_string().into());
                cx.notify();
            }
        }
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.lines.clone();
        let (added, removed) = lines.iter().fold((0, 0), |(a, r), line| match line.kind {
            DiffLineKind::Added => (a + 1, r),
            DiffLineKind::Removed => (a, r + 1),
            _ => (a, r),
        });
        let path = self.path.clone();
        let deleted = !self.root.join(&self.path).exists();

        let body = match &self.error {
            Some(error) => div()
                .flex_1()
                .p_4()
                .text_color(palette::removed())
                .child(error.clone())
                .into_any_element(),
            None => {
                // La lista mide una sola fila para saber cuánto se puede desplazar en horizontal.
                let widest = widest_line(&lines);
                uniform_list("diff-lines", lines.len(), move |range, _, _| {
                    range.map(|index| render_line(&lines[index])).collect()
                })
                .with_width_from_item(widest)
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .flex_1()
                .into_any_element()
            }
        };

        div()
            .track_focus(&self.focus)
            .key_context("DiffView")
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::editor_bg())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(26.0))
                    .px_3()
                    .text_xs()
                    .border_b_1()
                    .border_color(palette::border())
                    .text_color(palette::text_muted())
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .min_w_0()
                            .child(div().truncate().child(match self.staged {
                                true => "Cambios en stage (índice ↔ HEAD)",
                                false => "Cambios sin stage (carpeta de trabajo ↔ índice)",
                            }))
                            .child(div().text_color(palette::added()).child(format!("+{added}")))
                            .child(div().text_color(palette::removed()).child(format!("−{removed}"))),
                    )
                    .when(!deleted, |el| {
                        el.child(
                            div()
                                .id("diff-open-file")
                                .flex_none()
                                .px_2()
                                .rounded_sm()
                                .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(DiffEvent::OpenFile(path.clone()))
                                }))
                                .child("Abrir archivo ↗"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .font_family(palette::mono_font())
                    .text_size(px(palette::mono_size()))
                    .child(body),
            )
    }
}

/// Los tabuladores se ven a cuatro espacios, como en el editor.
fn display_text(line: &DiffLine) -> String {
    line.text.replace('\t', "    ")
}

/// Índice de la línea que se ve más larga.
fn widest_line(lines: &[DiffLine]) -> Option<usize> {
    (0..lines.len()).max_by_key(|index| display_text(&lines[*index]).chars().count())
}

fn render_line(line: &DiffLine) -> gpui::AnyElement {
    let number = |n: Option<usize>| {
        div()
            .flex_none()
            .w(px(44.0))
            .pr_2()
            .flex()
            .justify_end()
            .text_color(palette::text_muted())
            .child(n.map(|n| n.to_string()).unwrap_or_default())
    };
    let (sign, color, background) = match line.kind {
        DiffLineKind::Added => ("+", palette::text(), Some(palette::added().opacity(0.14))),
        DiffLineKind::Removed => ("−", palette::text(), Some(palette::removed().opacity(0.14))),
        DiffLineKind::Hunk => ("", palette::accent(), Some(palette::hover_bg())),
        DiffLineKind::Note => ("", palette::text_muted(), None),
        DiffLineKind::Context => (" ", palette::text(), None),
    };
    let text = display_text(line);
    div()
        .flex()
        .h(px(palette::mono_size() * 1.5))
        .items_center()
        .whitespace_nowrap()
        .text_color(color)
        .when_some(background, |el, bg| el.bg(bg))
        .child(number(line.old))
        .child(number(line.new))
        .child(div().flex_none().w(px(16.0)).text_color(palette::text_muted()).child(sign))
        .child(div().flex_none().pr_4().child(text))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> DiffLine {
        DiffLine { kind: DiffLineKind::Context, old: None, new: None, text: text.to_string() }
    }

    #[test]
    fn widest_line_counts_tabs_as_four_spaces() {
        assert_eq!(widest_line(&[line("abcdef"), line("\t\tx"), line("ab")]), Some(1));
        assert_eq!(widest_line(&[]), None);
    }
}
