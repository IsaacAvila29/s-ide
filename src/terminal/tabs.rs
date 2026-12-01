//! Pestañas de terminales de un agente.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, Subscription,
    Window, div, prelude::*, px,
};

use super::{TerminalEvent, TerminalView};
use crate::{
    keymap::{CloseTab, NewTerminal, NextTab, PrevTab, SplitTerminal},
    palette,
};

struct Tab {
    view: Entity<TerminalView>,
    _events: Subscription,
}

pub struct TerminalTabs {
    cwd: PathBuf,
    tabs: Vec<Tab>,
    active: usize,
    /// Foco de reserva cuando no queda ninguna terminal abierta.
    focus: FocusHandle,
    error: Option<String>,
}

/// Se cerró la última terminal del grupo: si hay otras divisiones, el espacio de trabajo
/// quita esta.
pub struct TerminalTabsEmptied;

impl EventEmitter<TerminalTabsEmptied> for TerminalTabs {}

impl Focusable for TerminalTabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.tabs.get(self.active) {
            Some(tab) => tab.view.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl TerminalTabs {
    pub fn new(cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this =
            Self { cwd, tabs: Vec::new(), active: 0, focus: cx.focus_handle(), error: None };
        this.add(window, cx);
        this
    }

    /// Abre una terminal nueva en la carpeta del agente y la deja activa.
    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_in(self.cwd.clone(), window, cx);
    }

    /// Abre una terminal nueva en otra carpeta (p. ej. desde el explorador).
    pub fn add_in(&mut self, cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let view = match TerminalView::open(Some(cwd), window, cx) {
            Ok(view) => view,
            Err(error) => {
                self.error = Some(format!("No se pudo abrir la terminal: {error}"));
                cx.notify();
                return;
            }
        };
        self.error = None;
        let events = cx.subscribe_in(&view, window, Self::on_terminal_event);
        self.tabs.push(Tab { view, _events: events });
        self.active = self.tabs.len() - 1;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    fn on_terminal_event(
        &mut self,
        terminal: &Entity<TerminalView>,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalEvent::TitleChanged => cx.notify(),
            // El shell terminó (`exit`, Ctrl+D): su pestaña se cierra sola.
            TerminalEvent::Exited => {
                if let Some(index) = self.tabs.iter().position(|tab| &tab.view == terminal) {
                    self.close(index, window, cx);
                }
            }
        }
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active = index;
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    fn close(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let had_focus = self.focus_handle(cx).contains_focused(window, cx);
        self.tabs.remove(index);
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if had_focus {
            self.focus_active(window, cx);
        }
        if self.tabs.is_empty() {
            cx.emit(TerminalTabsEmptied);
        }
        cx.notify();
    }


    fn cycle(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.len() as isize;
        if count > 0 {
            let next = (self.active as isize + step).rem_euclid(count) as usize;
            self.activate(next, window, cx);
        }
    }

    fn render_tab(&self, index: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let active = index == self.active;
        let title = self.tabs[index].view.read(cx).title();

        div()
            .id(("terminal-tab", index))
            .group("terminal-tab")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h_full()
            .max_w(px(220.0))
            .pl_3()
            .pr_1()
            .border_r_1()
            .border_color(palette::border())
            .text_color(if active { palette::text() } else { palette::text_muted() })
            .when(active, |tab| tab.bg(palette::editor_bg()))
            .hover(|tab| tab.text_color(palette::text()))
            .on_click(cx.listener(move |this, _, window, cx| this.activate(index, window, cx)))
            .child(div().truncate().child(title))
            .child(
                div()
                    .id(("terminal-tab-close", index))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.0))
                    .rounded_sm()
                    .invisible()
                    .when(active, |close| close.visible())
                    .group_hover("terminal-tab", |close| close.visible())
                    .hover(|close| close.bg(palette::selected_bg()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| this.close(index, window, cx)))
                    .child("×"),
            )
            .into_any_element()
    }
}

impl Render for TerminalTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<_> = (0..self.tabs.len()).map(|index| self.render_tab(index, cx)).collect();

        let body = match self.tabs.get(self.active) {
            Some(tab) => div().flex_1().min_h_0().child(tab.view.clone()),
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(
                    self.error
                        .clone()
                        .unwrap_or_else(|| "Sin terminales. Ctrl+Shift+` abre una.".to_string()),
                ),
        };

        div()
            .key_context("TerminalTabs")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| this.add(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.close(this.active, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle(1, window, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle(-1, window, cx)))
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::editor_bg())
            .border_l_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.0))
                    .bg(palette::panel_bg())
                    .border_b_1()
                    .border_color(palette::border())
                    .children(tabs)
                    .child(
                        div()
                            .id("terminal-tab-new")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .mx_1()
                            .rounded_sm()
                            .text_color(palette::text_muted())
                            .hover(|button| {
                                button.bg(palette::selected_bg()).text_color(palette::text())
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)))
                            .child("+"),
                    )
                    .child(
                        div()
                            .id("terminal-split")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded_sm()
                            .text_color(palette::text_muted())
                            .hover(|button| {
                                button.bg(palette::selected_bg()).text_color(palette::text())
                            })
                            // El foco pasa a esta división para que el espacio de trabajo
                            // sepa cuál partir.
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.focus_active(window, cx);
                                window.dispatch_action(Box::new(SplitTerminal), cx);
                            }))
                            .child("◫"),
                    ),
            )
            .child(body)
    }
}
