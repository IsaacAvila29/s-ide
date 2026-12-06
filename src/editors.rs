//! Zona del editor: uno o varios grupos de pestañas lado a lado (⌘\ divide), con
//! archivos abiertos o diffs. Las pestañas se pueden arrastrar de un grupo a otro.

use gpui::{
    AnyElement, Context, MouseButton, Pixels, SharedString, Window, div, prelude::*, px,
};
use gpui_kit::component::{h_resizable, resizable_panel};

use crate::{
    file_menu::Target,
    ghost, icons, palette,
    workspace::{TabView, Workspace},
};

/// Pestaña que se está arrastrando, y lo que se dibuja bajo el puntero.
#[derive(Clone)]
pub(crate) struct DraggedTab {
    group: usize,
    index: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_sm()
            .bg(palette::panel_bg())
            .border_1()
            .border_color(palette::accent())
            .text_color(palette::text())
            .text_size(px(palette::ui_size()))
            .font_family(palette::ui_font())
            .child(self.title.clone())
    }
}

impl Workspace {
    pub(crate) fn render_editors(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.active_agent() else {
            return empty_editor().into_any_element();
        };
        let count = agent.groups.len();
        if count == 1 {
            return self.render_group(0, cx);
        }
        // El id incluye cuántos hay, para repartir el espacio de nuevo al dividir.
        let mut row =
            h_resizable(SharedString::from(format!("editor-groups-{}-{count}", self.active)));
        for group in 0..count {
            row = row.child(
                resizable_panel()
                    .size_range(px(200.0)..Pixels::MAX)
                    .child(self.render_group(group, cx)),
            );
        }
        row.into_any_element()
    }

    fn render_group(&self, group: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.active_agent() else {
            return empty_editor().into_any_element();
        };
        let target = &agent.groups[group];
        let is_active_group = group == agent.active_group;
        let several = agent.groups.len() > 1;

        let drop_here = |el: gpui::Stateful<gpui::Div>, cx: &mut Context<Self>| {
            el.drag_over::<DraggedTab>(|style, _, _, _| style.bg(palette::hover_bg()))
                .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                    this.move_tab(dragged.group, dragged.index, group, window, cx)
                }))
        };

        let Some(current) = target.active_tab() else {
            return drop_here(
                div()
                    .id(("editor-group-empty", group))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .bg(palette::editor_bg())
                    .border_l_1()
                    .border_color(palette::border())
                    .overflow_hidden()
                    .text_center()
                    .text_color(palette::text_muted())
                    .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                        this.set_active_group(group, cx)
                    })),
                cx,
            )
            .child("Elige un archivo en el explorador, o Cmd+P para buscarlo por nombre")
            .into_any_element();
        };

        let tabs: Vec<AnyElement> = target
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let path = tab.path(cx);
                let title = tab.title(cx);
                let is_diff = matches!(tab.view, TabView::Diff(_));
                let dirty = tab.is_dirty(cx);
                let selected = index == target.active;
                let dragged =
                    DraggedTab { group, index, title: SharedString::from(title.clone()) };

                div()
                    .id(SharedString::from(format!("editor-tab-{group}-{index}")))
                    .group("editor-tab")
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
                    .text_color(if selected && is_active_group {
                        palette::text()
                    } else {
                        palette::text_muted()
                    })
                    .when(selected, |el| el.bg(palette::editor_bg()))
                    // La pestaña activa del grupo activo lleva una línea de acento arriba.
                    .when(selected && is_active_group && several, |el| {
                        el.border_t_1().border_color(palette::accent())
                    })
                    .when(is_diff, |el| el.italic())
                    .hover(|el| el.text_color(palette::text()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate_editor(group, index, window, cx)
                    }))
                    .on_drag(dragged, |tab, _, _, cx| cx.new(|_| tab.clone()))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener({
                            let path = path.clone();
                            move |this, event: &gpui::MouseDownEvent, _, cx| {
                                let target = Target::Tab { group, index, path: path.clone() };
                                this.open_context_menu(event.position, target, cx);
                            }
                        }),
                    )
                    // Clic central: cerrar, como en VSCode.
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            this.close_editor(group, index, window, cx)
                        }),
                    )
                    .child(icons::icon(icons::file_icon(path.rsplit('/').next().unwrap_or(&path))))
                    .child(div().truncate().child(title))
                    .child(
                        div()
                            .id(SharedString::from(format!("editor-tab-close-{group}-{index}")))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(18.0))
                            .rounded_sm()
                            // Con cambios sin guardar se ve un punto; al pasar el ratón, la ×.
                            .when(!selected && !dirty, |el| {
                                el.invisible().group_hover("editor-tab", |el| el.visible())
                            })
                            .when(dirty, |el| el.text_color(palette::modified()))
                            .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_editor(group, index, window, cx)
                            }))
                            .child(if dirty { "●" } else { "×" }),
                    )
                    .into_any_element()
            })
            .collect();

        let path = current.path(cx);
        let status = match current.view {
            TabView::Diff(_) => "diff",
            TabView::Markdown(_) => "vista previa · ⇧⌘V edita el texto",
            TabView::Editor(_) if !ghost::enabled() => "sugerencias: desactivadas",
            TabView::Editor(_) if ghost::busy() => "✦ Claude sugiriendo…",
            TabView::Editor(_) => "✦ sugerencias: Tab acepta",
        };

        let button = |id: SharedString, label: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded_sm()
                .text_color(palette::text_muted())
                .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                .child(label)
        };

        div()
            .key_context("Editors")
            .id(("editor-group", group))
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::editor_bg())
            .border_l_1()
            .border_color(palette::border())
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                this.set_active_group(group, cx)
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.0))
                    .bg(palette::panel_bg())
                    .border_b_1()
                    .border_color(palette::border())
                    .child(drop_here(
                        div()
                            .id(("editor-tabs", group))
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .items_center()
                            .overflow_x_scroll(),
                        cx,
                    )
                    .children(tabs))
                    // Como el botón de VSCode: un Markdown abierto se ve formateado al lado.
                    .when(
                        matches!(current.view, TabView::Editor(_))
                            && crate::markdown_view::is_markdown(&path),
                        |el| {
                            let path = path.clone();
                            el.child(
                                button(SharedString::from(format!("editor-preview-{group}")), "M↓")
                                    .w(px(30.0))
                                    .text_xs()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_preview(path.clone(), true, window, cx)
                                    })),
                            )
                        },
                    )
                    .child(
                        button(SharedString::from(format!("editor-split-{group}")), "◫")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.split_editor(group, None, window, cx)
                            })),
                    )
                    .when(several, |el| {
                        el.child(
                            button(SharedString::from(format!("editor-group-close-{group}")), "×")
                                .mr_1()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.close_editors(
                                        group,
                                        crate::workspace::CloseTabs::All,
                                        window,
                                        cx,
                                    )
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(22.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_xs()
                    .justify_between()
                    .gap_2()
                    .text_color(palette::text_muted())
                    .child(div().truncate().child(path.replace('/', " › ")))
                    .child(div().flex_none().child(status)),
            )
            .child(
                drop_here(div().id(("editor-body", group)).flex_1().min_h_0(), cx)
                    .child(current.element()),
            )
            .into_any_element()
    }
}

fn empty_editor() -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .bg(palette::editor_bg())
        .border_l_1()
        .border_color(palette::border())
        .text_color(palette::text_muted())
        .child("Cmd+O abre un proyecto")
}
