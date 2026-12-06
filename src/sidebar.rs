//! Barra lateral: un agente por worktree.

use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px};

use crate::{
    keymap::{NewAgent, OpenRepository},
    palette,
    workspace::{SidebarView, Workspace, dispatch},
};

impl Workspace {
    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> =
            (0..self.agents.len()).map(|index| self.render_agent(index, cx)).collect();
        let repository = self
            .main
            .as_ref()
            .and_then(|main| main.file_name())
            .map(|name| name.to_string_lossy().into_owned());

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::sidebar_bg())
            .border_r_1()
            .border_color(palette::border())
            .child(
                div()
                    .id("project")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(34.0))
                    .px_3()
                    .bg(palette::panel_bg())
                    .border_b_1()
                    .border_color(palette::border())
                    .hover(|el| el.bg(palette::hover_bg()))
                    .on_click(dispatch(OpenRepository))
                    .child(
                        div()
                            .truncate()
                            .child(repository.unwrap_or_else(|| "Abrir proyecto…".to_string())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child("⌘O  ▾"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(px(32.0))
                    .pl_3()
                    .pr_1()
                    .text_xs()
                    .bg(palette::header_bg())
                    .text_color(palette::header_text())
                    .when(palette::header_bold(), |el| el.font_weight(gpui::FontWeight::BOLD))
                    .child("AGENTES")
                    .child(
                        div()
                            .id("new-agent")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.0))
                            .rounded_sm()
                            .text_sm()
                            .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                            .on_click(dispatch(NewAgent))
                            .child("+"),
                    ),
            )
            .child(
                div().id("agents").flex_none().max_h(px(240.0)).overflow_y_scroll().children(rows),
            )
            .child(self.render_sidebar_switch(cx))
            .child(match self.sidebar_view {
                SidebarView::Files => self.render_explorer(cx),
                SidebarView::SourceControl => self.render_source_control(cx),
            })
            .children(self.message.clone().map(|message| {
                div()
                    .flex_none()
                    .p_2()
                    .border_t_1()
                    .border_color(palette::border())
                    .text_xs()
                    .text_color(palette::removed())
                    .child(message)
            }))
            .children(self.notice.clone().map(|notice| {
                div()
                    .flex_none()
                    .p_2()
                    .border_t_1()
                    .border_color(palette::border())
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(notice)
            }))
            .into_any_element()
    }

    /// Pestañas para cambiar entre el explorador de archivos y el control de código fuente.
    fn render_sidebar_switch(&self, cx: &mut Context<Self>) -> AnyElement {
        let changes = self.active_agent().map_or(0, |agent| agent.status.len());
        let tab = |id: &'static str, label: String, view: SidebarView, cx: &mut Context<Self>| {
            let selected = self.sidebar_view == view;
            div()
                .id(id)
                .flex()
                .items_center()
                .h_full()
                .px_2()
                .border_b_2()
                .border_color(if selected { palette::accent() } else { gpui::transparent_black() })
                .text_color(if selected { palette::header_text() } else { palette::text_muted() })
                .hover(|el| el.text_color(palette::text()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.sidebar_view = view;
                    if view == SidebarView::SourceControl {
                        this.refresh(false, window, cx);
                    }
                    cx.notify();
                }))
                .child(label)
        };
        let changes_label = match changes {
            0 => "CAMBIOS".to_string(),
            n => format!("CAMBIOS  {n}"),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(28.0))
            .px_1()
            .border_t_1()
            .border_color(palette::border())
            .text_xs()
            .bg(palette::header_bg())
            .when(palette::header_bold(), |el| el.font_weight(gpui::FontWeight::BOLD))
            .child(tab("sidebar-files", "ARCHIVOS".to_string(), SidebarView::Files, cx))
            .when(self.is_repository, |el| {
                el.child(tab("sidebar-scm", changes_label, SidebarView::SourceControl, cx))
            })
            .into_any_element()
    }

    fn render_agent(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let agent = &self.agents[index];
        let active = index == self.active;
        let (added, removed) = (agent.changes.added(), agent.changes.removed());
        let files = agent.changes.files.len();

        let stats = if files == 0 {
            div().text_color(palette::text_muted()).child("sin cambios")
        } else {
            div()
                .flex()
                .gap_2()
                .child(div().text_color(palette::added()).child(format!("+{added}")))
                .child(div().text_color(palette::removed()).child(format!("−{removed}")))
                .child(div().text_color(palette::text_muted()).child(if files == 1 {
                    "1 archivo".to_string()
                } else {
                    format!("{files} archivos")
                }))
        };

        div()
            .id(("agent", index))
            .group("agent")
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .pl_3()
            .pr_1()
            .py_1()
            .border_l_2()
            .border_color(if active { palette::accent() } else { palette::sidebar_bg() })
            .when(active, |el| el.bg(palette::selected_bg()))
            .hover(|el| el.bg(palette::hover_bg()))
            .on_click(cx.listener(move |this, _, window, cx| this.select_agent(index, window, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().truncate().child(agent.worktree.name()))
                            .when(agent.worktree.is_main, |el| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(palette::text_muted())
                                        .child("principal"),
                                )
                            }),
                    )
                    .child(div().text_xs().child(stats)),
            )
            .when(!agent.worktree.is_main, |el| {
                el.child(
                    div()
                        .id(("agent-close", index))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(20.0))
                        .rounded_sm()
                        .text_color(palette::text_muted())
                        .invisible()
                        .group_hover("agent", |el| el.visible())
                        .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_agent(index, window, cx)
                        }))
                        .child("×"),
                )
            })
            .into_any_element()
    }
}
