//! Menús contextuales (clic derecho) del explorador y de las pestañas de archivos.

use gpui::{AnyElement, ClipboardItem, Context, MouseButton, Pixels, Point, Window, div, prelude::*, px};

use crate::{
    fsops, git, palette,
    workspace::{CloseTabs, PickerKind, Workspace},
};

/// Sobre qué se abrió el menú.
#[derive(Clone)]
pub(crate) enum Target {
    /// El fondo del explorador: la raíz del proyecto.
    Root,
    Dir(String),
    File(String),
    /// Una pestaña de archivo abierto: su grupo, su posición y su ruta.
    Tab { group: usize, index: usize, path: String },
}

impl Target {
    /// Carpeta donde se crearía algo nuevo.
    fn dir(&self) -> String {
        match self {
            Target::Root => String::new(),
            Target::Dir(path) => path.clone(),
            Target::File(path) | Target::Tab { path, .. } => fsops::parent(path).to_string(),
        }
    }

    fn path(&self) -> &str {
        match self {
            Target::Root => "",
            Target::Dir(path) | Target::File(path) | Target::Tab { path, .. } => path,
        }
    }
}

pub(crate) struct ContextMenu {
    pub position: Point<Pixels>,
    pub target: Target,
}

#[derive(Clone, Copy)]
enum Command {
    Open,
    NewFile,
    NewFolder,
    Reveal,
    OpenTerminal,
    CopyPath,
    CopyRelativePath,
    Rename,
    Trash,
    CloseTab,
    CloseOthers,
    CloseRight,
    CloseSaved,
    CloseAll,
    Split,
    Preview,
    Copy,
    Paste,
    Import,
    CopyToDesktop,
    Export,
}

/// Opciones del menú; `None` es un separador.
fn entries(target: &Target) -> Vec<Option<(&'static str, Command)>> {
    if matches!(target, Target::Tab { .. }) {
        return vec![
            Some(("Cerrar", Command::CloseTab)),
            Some(("Cerrar las demás", Command::CloseOthers)),
            Some(("Cerrar las de la derecha", Command::CloseRight)),
            Some(("Cerrar las guardadas", Command::CloseSaved)),
            Some(("Cerrar todas", Command::CloseAll)),
            None,
            Some(("Dividir a la derecha", Command::Split)),
            None,
            Some(("Copiar al Escritorio", Command::CopyToDesktop)),
            Some(("Exportar a…", Command::Export)),
            None,
            Some(("Copiar ruta", Command::CopyPath)),
            Some(("Copiar ruta relativa", Command::CopyRelativePath)),
            None,
            Some(("Mostrar en Finder", Command::Reveal)),
            Some(("Abrir en la terminal", Command::OpenTerminal)),
        ];
    }
    let mut entries = Vec::new();
    if let Target::File(path) = target {
        entries.push(Some(("Abrir", Command::Open)));
        if crate::markdown_view::is_markdown(path) {
            entries.push(Some(("Abrir vista previa", Command::Preview)));
        }
        entries.push(None);
    }
    entries.push(Some(("Nuevo archivo…", Command::NewFile)));
    entries.push(Some(("Nueva carpeta…", Command::NewFolder)));
    entries.push(Some(("Mover archivos aquí…", Command::Import)));
    entries.push(None);
    if !matches!(target, Target::Root) {
        entries.push(Some(("Copiar", Command::Copy)));
    }
    entries.push(Some(("Pegar", Command::Paste)));
    if !matches!(target, Target::Root) {
        entries.push(Some(("Copiar al Escritorio", Command::CopyToDesktop)));
        entries.push(Some(("Exportar a…", Command::Export)));
    }
    entries.push(None);
    entries.push(Some(("Mostrar en Finder", Command::Reveal)));
    entries.push(Some(("Abrir en la terminal", Command::OpenTerminal)));
    entries.push(None);
    entries.push(Some(("Copiar ruta", Command::CopyPath)));
    if !matches!(target, Target::Root) {
        entries.push(Some(("Copiar ruta relativa", Command::CopyRelativePath)));
        entries.push(None);
        entries.push(Some(("Renombrar…", Command::Rename)));
        entries.push(Some(("Mover a la papelera", Command::Trash)));
    }
    entries
}

impl Workspace {
    pub(crate) fn open_context_menu(
        &mut self,
        position: Point<Pixels>,
        target: Target,
        cx: &mut Context<Self>,
    ) {
        if let (Some(agent), Target::Dir(path) | Target::File(path)) =
            (self.agents.get_mut(self.active), &target)
        {
            agent.tree_selected = Some(path.clone());
        }
        self.context_menu = Some(ContextMenu { position, target });
        cx.notify();
    }

    pub(crate) fn render_context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.context_menu.as_ref()?;
        let rows: Vec<AnyElement> = entries(&menu.target)
            .into_iter()
            .enumerate()
            .map(|(index, entry)| match entry {
                None => div()
                    .h(px(1.0))
                    .my_1()
                    .bg(palette::border())
                    .into_any_element(),
                Some((label, command)) => div()
                    .id(("menu-item", index))
                    .flex()
                    .items_center()
                    .h(px(22.0))
                    .px_4()
                    .hover(|el| el.bg(palette::accent()).text_color(gpui::white()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(menu) = this.context_menu.take() {
                            this.run_menu_command(command, menu.target, window, cx);
                        }
                        cx.notify();
                    }))
                    .child(label)
                    .into_any_element(),
            })
            .collect();

        // Fondo invisible a pantalla completa: cualquier clic fuera cierra el menú.
        let dismiss = || {
            cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                this.context_menu = None;
                cx.notify();
            })
        };
        Some(
            div()
                .id("menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, dismiss())
                .on_mouse_down(MouseButton::Right, dismiss())
                .child(
                    div()
                        .absolute()
                        .left(menu.position.x)
                        .top(menu.position.y)
                        .min_w(px(190.0))
                        .py_1()
                        .bg(palette::panel_bg())
                        .border_1()
                        .border_color(palette::border())
                        .shadow_md()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    fn run_menu_command(
        &mut self,
        command: Command,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.active_agent().map(|agent| agent.worktree.path.clone()) else {
            return;
        };
        let absolute = root.join(target.path());
        match command {
            Command::Open => self.open_file(target.path().to_string(), window, cx),
            Command::NewFile | Command::NewFolder => {
                let folder = matches!(command, Command::NewFolder);
                let dir = target.dir();
                let place = if dir.is_empty() { "la raíz del proyecto".to_string() } else { dir.clone() };
                let (title, kind) = match folder {
                    true => ("Nombre de la carpeta nueva", "la carpeta"),
                    false => ("Nombre del archivo nuevo", "el archivo"),
                };
                let hint = format!("Enter crea {kind} en {place} · admite subcarpetas (a/b) · Esc cancela");
                self.open_picker(
                    PickerKind::NewEntry { dir, folder },
                    title,
                    Vec::new(),
                    Some(&hint),
                    window,
                    cx,
                );
            }
            Command::Reveal => cx.reveal_path(&absolute),
            Command::OpenTerminal => {
                let dir = root.join(target.dir());
                self.new_terminal_in(Some(dir), window, cx);
            }
            Command::CopyPath => cx.write_to_clipboard(ClipboardItem::new_string(
                absolute.to_string_lossy().into_owned(),
            )),
            Command::CopyRelativePath => {
                cx.write_to_clipboard(ClipboardItem::new_string(target.path().to_string()))
            }
            Command::Rename => {
                let path = target.path().to_string();
                let name = path.rsplit('/').next().unwrap_or(&path).to_string();
                self.open_picker(
                    PickerKind::Rename { path },
                    "Nombre nuevo",
                    Vec::new(),
                    Some("Enter renombra · Esc cancela"),
                    window,
                    cx,
                );
                self.set_picker_text(&name, window, cx);
            }
            Command::Trash => self.trash_entry(target.path().to_string(), window, cx),
            Command::CloseTab | Command::CloseOthers | Command::CloseRight
            | Command::CloseSaved | Command::CloseAll => {
                let Target::Tab { group, index, .. } = target else { return };
                let which = match command {
                    Command::CloseTab => CloseTabs::One(index),
                    Command::CloseOthers => CloseTabs::Others(index),
                    Command::CloseRight => CloseTabs::RightOf(index),
                    Command::CloseSaved => CloseTabs::Saved,
                    _ => CloseTabs::All,
                };
                self.close_editors(group, which, window, cx);
            }
            Command::Split => {
                let Target::Tab { group, index, .. } = target else { return };
                self.split_editor(group, Some(index), window, cx);
            }
            Command::Preview => self.open_preview(target.path().to_string(), false, window, cx),
            Command::Copy => self.copy_entries(vec![target.path().to_string()], cx),
            Command::Paste => self.paste_entries(target.dir(), cx),
            Command::Import => self.prompt_import(target.dir(), window, cx),
            Command::CopyToDesktop => match fsops::desktop() {
                Some(desktop) => self.export_entries(vec![target.path().to_string()], desktop, cx),
                None => self.message = Some("No se encontró el Escritorio".into()),
            },
            Command::Export => self.prompt_export(vec![target.path().to_string()], window, cx),
        }
    }

    /// Enter en el campo de "nuevo archivo / nueva carpeta".
    pub(crate) fn create_entry(
        &mut self,
        dir: String,
        folder: bool,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.active_agent().map(|agent| agent.worktree.path.clone()) else {
            return;
        };
        let created = match folder {
            true => fsops::create_dir(&root, &dir, name),
            false => fsops::create_file(&root, &dir, name),
        };
        match created {
            Ok(relative) => {
                self.message = None;
                self.reload_files(cx);
                if let Some(agent) = self.agents.get_mut(self.active) {
                    agent.expanded.extend(crate::explorer::ancestors(&relative));
                    agent.tree_selected = Some(relative.clone());
                    if folder {
                        agent.expanded.insert(relative.clone());
                        agent.empty_dirs.push(relative.clone());
                    }
                }
                if !folder {
                    self.open_file(relative, window, cx);
                }
            }
            Err(error) => self.message = Some(error.to_string().into()),
        }
        cx.notify();
    }

    /// Enter en el campo de "renombrar".
    pub(crate) fn rename_entry(&mut self, path: String, name: &str, cx: &mut Context<Self>) {
        let Some(root) = self.active_agent().map(|agent| agent.worktree.path.clone()) else {
            return;
        };
        match fsops::rename(&root, &path, name) {
            Ok(renamed) => {
                self.message = None;
                self.follow_move(&path, &renamed, cx);
                self.reload_files(cx);
            }
            Err(error) => self.message = Some(error.to_string().into()),
        }
        cx.notify();
    }

    /// Tras renombrar o mover `old` a `new`: los archivos abiertos, sus vistas previas, las
    /// carpetas expandidas y la selección siguen a la ruta nueva.
    pub(crate) fn follow_move(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let root = agent.worktree.path.clone();
        let panes: Vec<_> = agent.tabs().filter_map(|tab| tab.editor().cloned()).collect();
        for pane in panes {
            let current = pane.read(cx).relative_path().to_string();
            if let Some(moved) = fsops::moved(&current, old, new) {
                let absolute = root.join(&moved);
                pane.update(cx, |pane, cx| pane.retarget(absolute, moved, cx));
            }
        }
        let previews: Vec<_> = agent
            .tabs()
            .filter_map(|tab| match &tab.view {
                crate::workspace::TabView::Markdown(preview) => Some(preview.clone()),
                _ => None,
            })
            .collect();
        for preview in previews {
            let current = preview.read(cx).path().to_string();
            if let Some(moved) = fsops::moved(&current, old, new) {
                preview.update(cx, |preview, cx| preview.retarget(moved, cx));
            }
        }
        agent.expanded = agent
            .expanded
            .drain()
            .map(|dir| fsops::moved(&dir, old, new).unwrap_or(dir))
            .collect();
        for dir in &mut agent.empty_dirs {
            if let Some(moved) = fsops::moved(dir, old, new) {
                *dir = moved;
            }
        }
        agent.expanded.extend(crate::explorer::ancestors(new));
        agent.tree_selected = Some(new.to_string());
    }

    pub(crate) fn trash_entry(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.active_agent().map(|agent| agent.worktree.path.clone()) else {
            return;
        };
        let is_dir = root.join(&path).is_dir();
        let question = match is_dir {
            true => format!("¿Mover la carpeta «{path}» y todo su contenido a la papelera?"),
            false => format!("¿Mover «{path}» a la papelera?"),
        };
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            &question,
            Some("Se puede recuperar desde la Papelera."),
            &["Mover a la papelera", "Cancelar"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let work_root = root.clone();
            let work_path = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { fsops::trash(&work_root, &work_path) })
                .await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(()) => {
                        this.message = None;
                        let gone = |file: &str| fsops::moved(file, &path, "").is_some();
                        let active_root = this.active_agent().map(|a| a.worktree.path.clone());
                        if let Some(agent) =
                            this.agents.iter_mut().find(|agent| agent.worktree.path == root)
                        {
                            agent.empty_dirs.retain(|dir| !gone(dir));
                            agent.tree_selected = None;
                        }
                        // Las pestañas de lo borrado se cierran.
                        if active_root.as_ref() == Some(&root) {
                            let closing: Vec<_> = this
                                .active_agent()
                                .map(|agent| {
                                    agent.tabs().filter(|tab| gone(&tab.path(cx))).map(|tab| tab.id()).collect()
                                })
                                .unwrap_or_default();
                            if !closing.is_empty() {
                                this.remove_tabs(&closing, window, cx);
                            }
                        }
                        this.reload_files(cx);
                    }
                    Err(error) => this.message = Some(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Vuelve a listar los archivos del agente activo tras un cambio hecho desde aquí.
    pub(crate) fn reload_files(&mut self, cx: &mut Context<Self>) {
        let is_repository = self.is_repository;
        if let Some(agent) = self.agents.get_mut(self.active) {
            agent.files = git::project_files(&agent.worktree.path, is_repository);
            agent.prune_empty_dirs();
        }
        cx.notify();
    }
}
