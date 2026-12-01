//! Selector rápido: un campo de texto con una lista filtrada debajo.
//! Sirve para abrir archivos (Cmd+P), la paleta de comandos y pedir un texto corto.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};

use crate::palette;

const VISIBLE_ROWS: usize = 12;
const MAX_MATCHES: usize = 200;

#[derive(Clone)]
pub struct PickerItem {
    pub label: SharedString,
    pub detail: Option<SharedString>,
}

pub enum PickerEvent {
    /// Enter: el elemento elegido (índice en la lista original), si hay, y el texto escrito.
    Confirm { index: Option<usize>, query: String },
    /// Escape, o el botón de cerrar.
    Dismiss,
}

pub struct Picker {
    input: Entity<InputState>,
    items: Vec<PickerItem>,
    matches: Vec<usize>,
    selected: usize,
    scroll: usize,
    hint: Option<SharedString>,
    _input_events: Subscription,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Focusable for Picker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Picker {
    pub fn new(
        placeholder: &str,
        items: Vec<PickerItem>,
        hint: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.to_string()));
        let events = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    this.filter(&input.read(cx).value());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let query = input.read(cx).value().to_string();
                    let index = this.matches.get(this.selected).copied();
                    cx.emit(PickerEvent::Confirm { index, query });
                }
                _ => {}
            }
        });
        let mut this = Self {
            input,
            items,
            matches: Vec::new(),
            selected: 0,
            scroll: 0,
            hint: hint.map(|hint| hint.to_string().into()),
            _input_events: events,
        };
        this.filter("");
        this
    }

    fn filter(&mut self, query: &str) {
        let mut scored: Vec<(i32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| fuzzy_score(query, &item.label).map(|s| (s, index)))
            .collect();
        // Mejor puntuación primero; a igualdad, el orden original.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.truncate(MAX_MATCHES);
        self.matches = scored.into_iter().map(|(_, index)| index).collect();
        self.selected = 0;
        self.scroll = 0;
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        if self.matches.is_empty() {
            return;
        }
        let count = self.matches.len() as isize;
        self.selected = (self.selected as isize + step).rem_euclid(count) as usize;
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + VISIBLE_ROWS {
            self.scroll = self.selected + 1 - VISIBLE_ROWS;
        }
        cx.notify();
    }

    /// Pone el cursor en el campo de texto.
    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Rellena el campo (p. ej. con el nombre actual al renombrar).
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value(text.to_string(), window, cx));
    }

    fn confirm_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().to_string();
        cx.emit(PickerEvent::Confirm { index: self.matches.get(row).copied(), query });
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = self
            .matches
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(VISIBLE_ROWS)
            .map(|(row, &index)| {
                let item = &self.items[index];
                div()
                    .id(("picker-row", row))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(26.0))
                    .px_3()
                    .when(row == self.selected, |el| el.bg(palette::selected_bg()))
                    .hover(|el| el.bg(palette::hover_bg()))
                    .on_click(cx.listener(move |this, _, _, cx| this.confirm_row(row, cx)))
                    .child(div().truncate().child(item.label.clone()))
                    .children(item.detail.clone().map(|detail| {
                        div().flex_none().text_color(palette::text_muted()).child(detail)
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.move_selection(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.move_selection(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|_, _: &Escape, _, cx| {
                cx.emit(PickerEvent::Dismiss);
                cx.stop_propagation();
            }))
            .occlude()
            .flex()
            .flex_col()
            .w(px(560.0))
            .bg(palette::panel_bg())
            .border_1()
            .border_color(palette::border())
            .rounded_md()
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.input)))
                    .child(
                        div()
                            .id("picker-close")
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded_sm()
                            .text_color(palette::text_muted())
                            .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))
                            .child("×"),
                    ),
            )
            .children(rows)
            .children(self.hint.clone().filter(|_| self.items.is_empty()).map(|hint| {
                div().px_3().pb_2().text_color(palette::text_muted()).child(hint)
            }))
    }
}

/// Coincidencia difusa por subsecuencia, sin distinguir mayúsculas. Puntúa más las
/// letras consecutivas y las que empiezan palabra o nombre de archivo.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() {
        return Some(0);
    }
    let mut score = 0;
    let mut next = 0;
    let mut previous: Option<char> = None;
    let mut last_match: Option<usize> = None;
    let basename_start = candidate.rfind('/').map_or(0, |i| candidate[..=i].chars().count());

    for (position, ch) in candidate.chars().enumerate() {
        if next < query.len() && ch.to_lowercase().eq(query[next].to_lowercase()) {
            score += 10;
            if last_match.is_some_and(|last| last + 1 == position) {
                score += 15;
            }
            if previous.is_none_or(|p| matches!(p, '/' | '_' | '-' | '.' | ' ')) {
                score += 10;
            }
            if position >= basename_start {
                score += 5;
            }
            last_match = Some(position);
            next += 1;
        }
        previous = Some(ch);
    }
    (next == query.len()).then(|| score - candidate.chars().count() as i32 / 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_every_query_letter_in_order() {
        assert!(fuzzy_score("wks", "src/workspace.rs").is_some());
        assert!(fuzzy_score("skw", "src/workspace.rs").is_none());
        assert_eq!(fuzzy_score("", "cualquiera"), Some(0));
        assert!(fuzzy_score("MAIN", "src/main.rs").is_some());
    }

    #[test]
    fn prefers_file_name_and_consecutive_matches() {
        let name = fuzzy_score("view", "src/terminal/view.rs").unwrap();
        let scattered = fuzzy_score("view", "vendor/index/ever_wide.rs").unwrap();
        let in_dir = fuzzy_score("view", "src/view/mod.rs").unwrap();
        assert!(name > scattered);
        assert!(name > in_dir);
    }
}
