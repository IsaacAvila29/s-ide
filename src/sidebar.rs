//! Barra lateral: un agente por worktree.

use gpui::{AnyElement, Context, MouseButton, div, linear_color_stop, linear_gradient, prelude::*, px, rgb};

use crate::{
    keymap::{NewAgent, OpenRepository},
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

        let repository2 = "AAAAA";

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xffffff))
            .border_r_1()
            .border_color(rgb(0xaca899))
            .child(
                //Esta es la parte donde se pone el nombre del proyecto
                div()
                    .id("project")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(34.0))
                    .px_3()
                    //No perder de vista esta linea, dado que la voy a modificar despues
                    .bg(gpui::white())
                    .border_b_1()
                    .border_color(rgb(0xaca899))
                    .hover(|el| el.bg(rgb(0xe0e8f6)))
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
                            .text_color(rgb(0x6d6d6d))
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
                    .bg(linear_gradient(90.0, linear_color_stop(rgb(0x0a246a), 0.0), linear_color_stop(rgb(0xa6caf0), 1.0)))
                    .text_color(rgb(0xffffff))
                    .font_weight(gpui::FontWeight::BOLD)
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
                            .hover(|el| el.bg(rgb(0xc1d2ee)).text_color(rgb(0x000000)))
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
                    .border_color(rgb(0xaca899))
                    .text_xs()
                    .text_color(rgb(0xc00000))
                    .child(message)
            }))
            .children(self.notice.clone().map(|notice| {
                div()
                    .flex_none()
                    .p_2()
                    .border_t_1()
                    .border_color(rgb(0xaca899))
                    .text_xs()
                    .text_color(rgb(0x6d6d6d))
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
                .border_color(if selected { rgb(0x316ac5).into() } else { gpui::transparent_black() })
                .text_color(if selected { rgb(0xffffff) } else { rgb(0x6d6d6d) })
                .hover(|el| el.text_color(rgb(0x000000)))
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
            .border_color(rgb(0xaca899))
            .text_xs()
            .bg(linear_gradient(90.0, linear_color_stop(rgb(0x0a246a), 0.0), linear_color_stop(rgb(0xa6caf0), 1.0)))
            .font_weight(gpui::FontWeight::BOLD)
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
            div().text_color(rgb(0x6d6d6d)).child("sin cambios")
        } else {
            div()
                .flex()
                .gap_2()
                .child(div().text_color(rgb(0x008000)).child(format!("+{added}")))
                .child(div().text_color(rgb(0xc00000)).child(format!("−{removed}")))
                .child(div().text_color(rgb(0x6d6d6d)).child(if files == 1 {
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
            .border_color(if active { rgb(0x316ac5) } else { rgb(0xffffff) })
            .when(active, |el| el.bg(rgb(0xc1d2ee)))
            .hover(|el| el.bg(rgb(0xe0e8f6)))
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
                                        .text_color(rgb(0x6d6d6d))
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
                        .text_color(rgb(0x6d6d6d))
                        .invisible()
                        .group_hover("agent", |el| el.visible())
                        .hover(|el| el.bg(rgb(0xc1d2ee)).text_color(rgb(0x000000)))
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
