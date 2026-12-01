//! Panel de control de código fuente, como el de VSCode: cambios en stage y sin stage
//! del agente activo, commit, sincronizar con el remoto y diff de cada archivo.

use std::path::Path;

use gpui::{AnyElement, Context, MouseButton, PromptLevel, SharedString, Window, div, prelude::*, px};
use gpui_kit::component::input::Input;

use crate::{
    explorer::kind_color,
    fsops,
    git::{self, ChangeKind, FileStatus},
    palette,
    workspace::Workspace,
};

type Done = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    /// Lanza una operación de git en segundo plano y, al terminar, refresca el estado.
    fn run_git(
        &mut self,
        label: &'static str,
        op: impl FnOnce(&Path) -> anyhow::Result<()> + Send + 'static,
        done: Option<Done>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.git_busy.is_some() {
            return;
        }
        let Some(root) = self.active_agent().map(|agent| agent.worktree.path.clone()) else {
            return;
        };
        self.git_busy = Some(label);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let work_root = root.clone();
            let (result, status) = cx
                .background_executor()
                .spawn(async move {
                    let result = op(&work_root);
                    (result, git::status(&work_root).unwrap_or_default())
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.git_busy = None;
                if let Some(agent) = this.agents.iter_mut().find(|a| a.worktree.path == root) {
                    agent.status = status;
                }
                match result {
                    Ok(()) => {
                        this.message = None;
                        if let Some(done) = done {
                            done(this, window, cx);
                        }
                    }
                    Err(error) => this.message = Some(format!("{label}: {error:#}").into()),
                }
                this.reload_diffs(cx);
                this.refresh(false, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Recalcula los diffs abiertos del agente activo.
    fn reload_diffs(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let diffs: Vec<_> = agent
            .tabs()
            .filter_map(|tab| match &tab.view {
                crate::workspace::TabView::Diff(diff) => Some(diff.clone()),
                _ => None,
            })
            .collect();
        for diff in diffs {
            diff.update(cx, |diff, cx| diff.reload(cx));
        }
    }

    pub(crate) fn stage_paths(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.run_git("No se pudo hacer stage", move |root| git::stage(root, &paths), None, window, cx);
    }

    pub(crate) fn unstage_paths(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.run_git("No se pudo sacar de stage", move |root| git::unstage(root, &paths), None, window, cx);
    }

    /// Descarta los cambios sin stage de un archivo, tras confirmar. Un archivo nuevo va
    /// a la papelera.
    pub(crate) fn discard_path(&mut self, file: FileStatus, window: &mut Window, cx: &mut Context<Self>) {
        let untracked = file.unstaged == Some(ChangeKind::Untracked);
        let question = match untracked {
            true => format!("¿Mover el archivo nuevo «{}» a la papelera?", file.path),
            false => format!("¿Descartar los cambios de «{}»?", file.path),
        };
        let detail = match untracked {
            true => "Se puede recuperar desde la Papelera.",
            false => "Los cambios sin stage se pierden. No se puede deshacer.",
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &question,
            Some(detail),
            &["Descartar", "Cancelar"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                let path = file.path.clone();
                this.run_git(
                    "No se pudo descartar",
                    move |root| match untracked {
                        true => fsops::trash(root, &path),
                        false => git::discard(root, &path),
                    },
                    Some(Box::new(|this, _, cx| this.reload_files(cx))),
                    window,
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// Commit con el mensaje escrito. Sin nada en stage, entran todos los cambios.
    pub(crate) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.commit_input.read(cx).value().trim().to_string();
        let Some(agent) = self.active_agent() else { return };
        if agent.status.is_empty() {
            self.message = Some("No hay cambios para hacer commit".into());
            cx.notify();
            return;
        }
        if message.is_empty() {
            self.message = Some("Escribe un mensaje para el commit".into());
            self.commit_input.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }
        let stage_all = !agent.status.iter().any(|file| file.staged.is_some());
        self.run_git(
            "No se pudo hacer commit",
            move |root| git::commit(root, &message, stage_all),
            Some(Box::new(|this, window, cx| {
                this.commit_input.update(cx, |input, cx| input.set_value("", window, cx));
            })),
            window,
            cx,
        );
    }

    /// Baja y sube los commits de la rama (o la publica si aún no está en el remoto).
    pub(crate) fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let has_upstream = agent.info.upstream.is_some();
        self.run_git(
            "No se pudo sincronizar",
            move |root| git::sync(root, has_upstream),
            None,
            window,
            cx,
        );
    }

    pub(crate) fn render_source_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.active_agent() else {
            return div().flex_1().into_any_element();
        };
        if !self.is_repository {
            return div()
                .flex_1()
                .p_3()
                .text_color(palette::text_muted())
                .child("Esta carpeta no es un repositorio git.")
                .into_any_element();
        }

        let staged: Vec<&FileStatus> = agent.status.iter().filter(|f| f.staged.is_some()).collect();
        let unstaged: Vec<&FileStatus> =
            agent.status.iter().filter(|f| f.unstaged.is_some()).collect();
        let busy = self.git_busy.is_some();

        let commit_label = match (busy, staged.is_empty() && !unstaged.is_empty()) {
            (true, _) => "Trabajando…".to_string(),
            (false, true) => "✓ Commit (todos los cambios)".to_string(),
            (false, false) => "✓ Commit".to_string(),
        };
        let info = &agent.info;
        let sync_label = match &info.upstream {
            Some(_) => format!("⟳ {}↓ {}↑", info.behind, info.ahead),
            None => "↑ Publicar".to_string(),
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        if !staged.is_empty() {
            let paths: Vec<String> = staged.iter().map(|f| f.path.clone()).collect();
            rows.push(section_header(
                "scm-staged-header",
                "CAMBIOS EN STAGE",
                staged.len(),
                Some((
                    "−",
                    "Sacar todo de stage",
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.unstage_paths(paths.clone(), window, cx)
                    })),
                )),
            ));
            for (index, file) in staged.iter().enumerate() {
                rows.push(self.render_file(index, file, true, cx));
            }
        }
        let paths: Vec<String> = unstaged.iter().map(|f| f.path.clone()).collect();
        rows.push(section_header(
            "scm-changes-header",
            "CAMBIOS",
            unstaged.len(),
            (!unstaged.is_empty()).then(|| {
                let action: ClickHandler =
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.stage_paths(paths.clone(), window, cx)
                    }));
                ("+", "Hacer stage de todo", action)
            }),
        ));
        if unstaged.is_empty() {
            rows.push(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child("Sin cambios en la carpeta de trabajo")
                    .into_any_element(),
            );
        }
        for (index, file) in unstaged.iter().enumerate() {
            rows.push(self.render_file(index, file, false, cx));
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap_2()
                    .p_2()
                    .child(Input::new(&self.commit_input))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(
                                div()
                                    .id("scm-commit")
                                    .flex()
                                    .flex_1()
                                    .items_center()
                                    .justify_center()
                                    .h(px(26.0))
                                    .rounded_sm()
                                    .bg(palette::accent())
                                    .text_color(gpui::white())
                                    .when(busy, |el| el.opacity(0.6))
                                    .hover(|el| el.opacity(0.85))
                                    .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx)))
                                    .child(commit_label),
                            )
                            .child(
                                div()
                                    .id("scm-sync")
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .h(px(26.0))
                                    .px_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(palette::border())
                                    .text_xs()
                                    .hover(|el| el.bg(palette::hover_bg()))
                                    .on_click(cx.listener(|this, _, window, cx| this.sync(window, cx)))
                                    .child(sync_label),
                            ),
                    ),
            )
            .child(div().id("scm-files").flex_1().min_h_0().overflow_y_scroll().children(rows))
            .into_any_element()
    }

    fn render_file(
        &self,
        index: usize,
        file: &FileStatus,
        staged: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = match staged {
            true => file.staged,
            false => file.unstaged,
        }
        .unwrap_or(ChangeKind::Modified);
        let (dir, name) = match file.path.rsplit_once('/') {
            Some((dir, name)) => (dir.to_string(), name.to_string()),
            None => (String::new(), file.path.clone()),
        };
        let untracked = kind == ChangeKind::Untracked;
        let deleted = kind == ChangeKind::Deleted;
        let path = file.path.clone();
        let prefix = if staged { "scm-staged" } else { "scm-unstaged" };

        let action = |id: String| {
            div()
                .id(SharedString::from(id))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded_sm()
                .text_color(palette::text_muted())
                .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };

        let mut row = div()
            .id(SharedString::from(format!("{prefix}-{index}")))
            .group("scm-row")
            .flex()
            .items_center()
            .gap_1()
            .h(px(22.0))
            .pl_3()
            .pr_1()
            .hover(|el| el.bg(palette::hover_bg()))
            .on_click(cx.listener({
                let path = path.clone();
                move |this, _, window, cx| this.open_diff(path.clone(), staged, untracked, window, cx)
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .text_color(kind_color(kind))
                            .when(deleted, |el| el.line_through())
                            .child(name),
                    )
                    .child(div().truncate().text_xs().text_color(palette::text_muted()).child(dir)),
            );

        let hover_actions = div()
            .flex()
            .flex_none()
            .invisible()
            .group_hover("scm-row", |el| el.visible());
        let hover_actions = if staged {
            hover_actions.child(
                action(format!("{prefix}-unstage-{index}"))
                    .on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.unstage_paths(vec![path.clone()], window, cx)
                        }
                    }))
                    .child("−"),
            )
        } else {
            let file = file.clone();
            hover_actions
                .when(!deleted, |el| {
                    el.child(
                        action(format!("{prefix}-open-{index}"))
                            .on_click(cx.listener({
                                let path = path.clone();
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_file(path.clone(), window, cx)
                                }
                            }))
                            .child("↗"),
                    )
                })
                .child(
                    action(format!("{prefix}-discard-{index}"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.discard_path(file.clone(), window, cx)
                        }))
                        .child("↶"),
                )
                .child(
                    action(format!("{prefix}-stage-{index}"))
                        .on_click(cx.listener({
                            let path = path.clone();
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.stage_paths(vec![path.clone()], window, cx)
                            }
                        }))
                        .child("+"),
                )
        };
        row = row.child(hover_actions).child(
            div()
                .flex_none()
                .w(px(14.0))
                .text_xs()
                .text_color(kind_color(kind))
                .child(kind.letter()),
        );
        row.into_any_element()
    }
}

type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App)>;

fn section_header(
    id: &'static str,
    title: &'static str,
    count: usize,
    action: Option<(&'static str, &'static str, ClickHandler)>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(24.0))
        .pl_3()
        .pr_1()
        .mt_1()
        .text_xs()
        .text_color(palette::header_text())
        .when(palette::header_bold(), |el| el.font_weight(gpui::FontWeight::BOLD))
        .child(format!("{title}  {count}"))
        .children(action.map(|(label, _tooltip, handler)| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded_sm()
                .text_sm()
                .text_color(palette::text_muted())
                .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                .on_click(handler)
                .child(label)
        }))
        .into_any_element()
}
