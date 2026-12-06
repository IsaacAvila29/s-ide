//! Barra de estado, al pie de la ventana: rama de git, sincronización con el remoto,
//! cambios pendientes y el repositorio y pull request de GitHub.

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

use crate::{
    git::PullRequestState,
    workspace::Workspace,
};

/// Una celda de la barra; con `url`, un clic la abre en el navegador.
fn cell(id: &'static str, text: impl Into<SharedString>, url: Option<String>) -> AnyElement {
    let cell = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h_full()
        .px_2()
        .border_r_1()
        .border_color(rgb(0x2b2b2b))
        .child(text.into());
    match url {
        Some(url) => cell
            .hover(|el| el.bg(rgb(0x2a2d2e)))
            .on_click(move |_, _, cx| cx.open_url(&url))
            .into_any_element(),
        None => cell.into_any_element(),
    }
}

impl Workspace {
    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut cells: Vec<AnyElement> = Vec::new();

        // Errores y avisos del archivo activo, según su servidor de lenguaje.
        let problems = self
            .active_agent()
            .and_then(|agent| agent.active_editor())
            .map(|pane| pane.read(cx).diagnostic_counts());
        if let Some((errors, warnings)) = problems {
            cells.push(cell("status-problems", format!("⊗ {errors}  ⚠ {warnings}"), None));
        }

        match self.active_agent() {
            Some(agent) if self.is_repository => {
                let info = &agent.info;
                let dirty = if agent.changes.files.is_empty() { "" } else { "*" };
                let branch = match &info.branch {
                    Some(branch) => format!("⎇ {branch}{dirty}"),
                    None => format!("⎇ HEAD suelto{dirty}"),
                };
                cells.push(cell("status-branch", branch, None));

                // Como en VSCode: commits por bajar y por subir respecto al remoto.
                let sync = match &info.upstream {
                    Some(_) => format!("↓{} ↑{}", info.behind, info.ahead),
                    None => "sin publicar".to_string(),
                };
                cells.push(cell("status-sync", sync, None));

                let files = agent.changes.files.len();
                let changes = match files {
                    0 => "sin cambios".to_string(),
                    1 => format!("1 archivo  +{} −{}", agent.changes.added(), agent.changes.removed()),
                    _ => format!(
                        "{files} archivos  +{} −{}",
                        agent.changes.added(),
                        agent.changes.removed()
                    ),
                };
                cells.push(cell("status-changes", changes, None));

                if let Some(remote) = &info.github {
                    cells.push(cell(
                        "status-github",
                        format!("GitHub: {}", remote.slug),
                        Some(remote.url.clone()),
                    ));
                }
                if let Some(pull) = &agent.pull_request {
                    let state = match pull.state {
                        PullRequestState::Draft => "borrador",
                        PullRequestState::Open => "abierto",
                        PullRequestState::Merged => "fusionado",
                        PullRequestState::Closed => "cerrado",
                    };
                    cells.push(cell(
                        "status-pr",
                        format!("PR #{} {state}: {}", pull.number, pull.title),
                        Some(pull.url.clone()),
                    ));
                }
            }
            Some(_) => cells.push(cell("status-nogit", "sin git", None)),
            None => {}
        }

        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(22.0))
            .bg(rgb(0x252526))
            .border_t_1()
            .border_color(rgb(0x2b2b2b))
            .text_xs()
            .child(div().flex().items_center().h_full().min_w_0().overflow_hidden().children(cells))
            .into_any_element()
    }
}
