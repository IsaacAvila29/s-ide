//! Barra lateral: un agente por worktree.

use gpui::{AnyElement, Context, Hsla, MouseButton, div, prelude::*, px, rgb};
use gpui_kit::component::{Sizable, color_picker::ColorPicker};

use crate::{
    keymap::{NewAgent, OpenRepository},
    project_color::{FONDO_POR_DEFECTO, texto_sobre},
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
        // Color de la barra del proyecto: el guardado, o el gris de siempre.
        let fondo: Hsla = self
            .project_color
            .read(cx)
            .value()
            .unwrap_or_else(|| rgb(FONDO_POR_DEFECTO).into());
        let texto = texto_sobre(fondo);

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x181818))
            .border_r_1()
            .border_color(rgb(0x2b2b2b))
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
                    .bg(fondo)
                    .text_color(texto)
                    .border_b_1()
                    .border_color(rgb(0x2b2b2b))
                    .hover(move |el| el.bg(fondo.opacity(0.85)))
                    .on_click(dispatch(OpenRepository))
                    .child(
                        div()
                            .truncate()
                            .child(repository.unwrap_or_else(|| "Abrir proyecto…".to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            // Cuadrito para elegir el color de esta barra; solo con un proyecto abierto.
                            .when(self.main.is_some(), |el| {
                                el.child(
                                    div()
                                        .id("project-color")
                                        // Que el clic en el cuadrito no llegue a la barra
                                        // (que abriría «Abrir proyecto…»).
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(|_, _, cx| cx.stop_propagation())
                                        .child(ColorPicker::new(&self.project_color).xsmall()),
                                )
                            })
                            .child(div().text_xs().text_color(texto.opacity(0.6)).child("⌘O  ▾")),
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
                    .bg(rgb(0x181818))
                    .text_color(rgb(0x858585))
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
                            .hover(|el| el.bg(rgb(0x37373d)).text_color(rgb(0xcccccc)))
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
                    .border_color(rgb(0x2b2b2b))
                    .text_xs()
                    .text_color(rgb(0xf14c4c))
                    .child(message)
            }))
            .children(self.notice.clone().map(|notice| {
                div()
                    .flex_none()
                    .p_2()
                    .border_t_1()
                    .border_color(rgb(0x2b2b2b))
                    .text_xs()
                    .text_color(rgb(0x858585))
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
                .border_color(if selected { rgb(0x0078d4).into() } else { gpui::transparent_black() })
                .text_color(rgb(0x858585))
                .hover(|el| el.text_color(rgb(0xcccccc)))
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
            .border_color(rgb(0x2b2b2b))
            .text_xs()
            .bg(rgb(0x181818))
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
            div().text_color(rgb(0x858585)).child("sin cambios")
        } else {
            div()
                .flex()
                .gap_2()
                .child(div().text_color(rgb(0x73c991)).child(format!("+{added}")))
                .child(div().text_color(rgb(0xf14c4c)).child(format!("−{removed}")))
                .child(div().text_color(rgb(0x858585)).child(if files == 1 {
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
            .border_color(if active { rgb(0x0078d4) } else { rgb(0x181818) })
            .when(active, |el| el.bg(rgb(0x37373d)))
            .hover(|el| el.bg(rgb(0x2a2d2e)))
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
                                        .text_color(rgb(0x858585))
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
                        .text_color(rgb(0x858585))
                        .invisible()
                        .group_hover("agent", |el| el.visible())
                        .hover(|el| el.bg(rgb(0x37373d)).text_color(rgb(0xcccccc)))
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
