//! Espacio de trabajo: el repositorio abierto, sus agentes (uno por worktree) y los tres
//! paneles de la ventana: agentes + archivos, terminales y editor.

use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{
    Action, AnyElement, App, Context, Entity, EntityId, FocusHandle, Focusable,
    PathPromptOptions, Pixels, PromptLevel, ScrollHandle, SharedString, Subscription, Task,
    Window, div, prelude::*, px, rgb,
};
use gpui_kit::component::{
    color_picker::{ColorPickerEvent, ColorPickerState},
    h_resizable,
    input::{InputEvent, InputState},
    resizable_panel, v_resizable,
};

use crate::{
    diff_view::{DiffEvent, DiffView},
    markdown_view::{self, MarkdownEvent, MarkdownView},
    editor::{EditorEvent, EditorPane},
    explorer,
    git::{self, BranchInfo, Changes, FileStatus, PullRequest, Worktree},
    keymap::{self, *},
    picker::{Picker, PickerEvent, PickerItem},
    recent,
    terminal::{TerminalTabs, TerminalTabsEmptied},
};

const REFRESH_INTERVAL: Duration = Duration::from_secs(2);
/// Cada cuántos ciclos se refrescan todos los agentes y la lista de worktrees.
const FULL_REFRESH_EVERY: u32 = 4;
/// GitHub se consulta por red: con poca frecuencia.
const PULL_REQUEST_INTERVAL: Duration = Duration::from_secs(90);

/// Lo que muestra una pestaña del editor.
pub(crate) enum TabView {
    Editor(Entity<EditorPane>),
    Diff(Entity<DiffView>),
    Markdown(Entity<MarkdownView>),
}

/// Una pestaña del editor: un archivo abierto o el diff de un archivo.
pub(crate) struct OpenTab {
    pub view: TabView,
    _events: Subscription,
}

impl OpenTab {
    pub fn editor(&self) -> Option<&Entity<EditorPane>> {
        match &self.view {
            TabView::Editor(pane) => Some(pane),
            TabView::Diff(_) | TabView::Markdown(_) => None,
        }
    }

    pub fn id(&self) -> EntityId {
        match &self.view {
            TabView::Editor(pane) => pane.entity_id(),
            TabView::Diff(diff) => diff.entity_id(),
            TabView::Markdown(preview) => preview.entity_id(),
        }
    }

    /// Ruta relativa del archivo que muestra.
    pub fn path(&self, cx: &App) -> String {
        match &self.view {
            TabView::Editor(pane) => pane.read(cx).relative_path().to_string(),
            TabView::Diff(diff) => diff.read(cx).path().to_string(),
            TabView::Markdown(preview) => preview.read(cx).path().to_string(),
        }
    }

    /// Identifica la pestaña dentro de un grupo, para no abrir dos veces lo mismo.
    pub fn key(&self, cx: &App) -> String {
        match &self.view {
            TabView::Editor(pane) => pane.read(cx).relative_path().to_string(),
            TabView::Diff(diff) => diff.read(cx).key(),
            TabView::Markdown(preview) => preview.read(cx).key(),
        }
    }

    pub fn title(&self, cx: &App) -> String {
        match &self.view {
            TabView::Editor(pane) => {
                let path = pane.read(cx).relative_path();
                path.rsplit('/').next().unwrap_or(path).to_string()
            }
            TabView::Diff(diff) => diff.read(cx).title(),
            TabView::Markdown(preview) => preview.read(cx).title(),
        }
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.editor().is_some_and(|pane| pane.read(cx).is_dirty())
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.view {
            TabView::Editor(pane) => pane.focus_handle(cx),
            TabView::Diff(diff) => diff.focus_handle(cx),
            TabView::Markdown(preview) => preview.focus_handle(cx),
        }
    }

    pub fn element(&self) -> AnyElement {
        match &self.view {
            TabView::Editor(pane) => pane.clone().into_any_element(),
            TabView::Diff(diff) => diff.clone().into_any_element(),
            TabView::Markdown(preview) => preview.clone().into_any_element(),
        }
    }
}

/// Un grupo de pestañas del editor; varios grupos se ven lado a lado (⌘\\).
#[derive(Default)]
pub(crate) struct EditorGroup {
    pub tabs: Vec<OpenTab>,
    pub active: usize,
}

impl EditorGroup {
    pub fn active_tab(&self) -> Option<&OpenTab> {
        self.tabs.get(self.active)
    }
}

/// Una división del panel de terminales, con sus propias pestañas.
pub(crate) struct TerminalGroup {
    pub view: Entity<TerminalTabs>,
    _events: Subscription,
}

/// Qué muestra la barra lateral bajo la lista de agentes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SidebarView {
    Files,
    SourceControl,
}

pub(crate) struct Agent {
    pub worktree: Worktree,
    pub base: String,
    pub changes: Changes,
    /// Rama, remoto y sincronización, para la barra de estado.
    pub info: BranchInfo,
    pub pull_request: Option<PullRequest>,
    /// Cuándo se consultó GitHub por última vez.
    pub pull_request_checked: Option<Instant>,
    /// Divisiones del panel de terminales, lado a lado.
    pub terminals: Vec<TerminalGroup>,
    pub active_terminal: usize,
    /// Estado de cada archivo frente al índice, para el panel de control de código fuente.
    pub status: Vec<FileStatus>,
    /// Archivos del worktree (sin los ignorados por git), para el explorador y Cmd+P.
    pub files: Vec<String>,
    /// Carpetas expandidas en el explorador.
    pub expanded: HashSet<String>,
    /// Carpetas creadas desde aquí que aún no tienen archivos (git no las lista).
    pub empty_dirs: Vec<String>,
    /// Fila resaltada en el explorador.
    pub tree_selected: Option<String>,
    /// Grupos del editor, lado a lado. Siempre hay al menos uno.
    pub groups: Vec<EditorGroup>,
    pub active_group: usize,
}

impl Agent {
    fn new(worktree: Worktree) -> Self {
        Self {
            worktree,
            base: "HEAD".into(),
            changes: Changes::default(),
            info: BranchInfo::default(),
            pull_request: None,
            pull_request_checked: None,
            terminals: Vec::new(),
            active_terminal: 0,
            status: Vec::new(),
            files: Vec::new(),
            expanded: HashSet::new(),
            empty_dirs: Vec::new(),
            tree_selected: None,
            groups: vec![EditorGroup::default()],
            active_group: 0,
        }
    }

    /// Lo que muestra el explorador: los archivos, más las carpetas vacías como `ruta/`.
    pub(crate) fn tree_entries(&self) -> Vec<String> {
        let mut entries = self.files.clone();
        entries.extend(self.empty_dirs.iter().map(|dir| format!("{dir}/")));
        entries
    }

    /// Olvida las carpetas vacías que ya no existen o que ya tienen archivos.
    pub(crate) fn prune_empty_dirs(&mut self) {
        let (root, files) = (&self.worktree.path, &self.files);
        self.empty_dirs.retain(|dir| {
            let prefix = format!("{dir}/");
            root.join(dir).is_dir() && !files.iter().any(|file| file.starts_with(&prefix))
        });
    }

    /// La pestaña activa del grupo activo.
    pub(crate) fn active_file(&self) -> Option<&OpenTab> {
        self.groups.get(self.active_group).and_then(EditorGroup::active_tab)
    }

    /// El editor de la pestaña activa, si es un archivo (no un diff).
    pub(crate) fn active_editor(&self) -> Option<Entity<EditorPane>> {
        self.active_file().and_then(OpenTab::editor).cloned()
    }

    /// Todas las pestañas de todos los grupos.
    pub(crate) fn tabs(&self) -> impl Iterator<Item = &OpenTab> {
        self.groups.iter().flat_map(|group| &group.tabs)
    }

    pub(crate) fn active_terminals(&self) -> Option<Entity<TerminalTabs>> {
        self.terminals
            .get(self.active_terminal)
            .or(self.terminals.first())
            .map(|group| group.view.clone())
    }

    /// Quita los grupos del editor que se quedaron vacíos (siempre queda uno).
    fn prune_groups(&mut self) {
        if self.groups.len() > 1 {
            let active = self.active_group;
            let removed_before =
                self.groups.iter().take(active).filter(|group| group.tabs.is_empty()).count();
            let active_kept = self.groups.get(active).is_some_and(|group| !group.tabs.is_empty());
            self.groups.retain(|group| !group.tabs.is_empty());
            if self.groups.is_empty() {
                self.groups.push(EditorGroup::default());
            }
            self.active_group = match active_kept {
                true => active - removed_before,
                // El activo desapareció: el que quedó en su lugar, o el anterior.
                false => (active - removed_before).min(self.groups.len() - 1),
            };
        }
        self.active_group = self.active_group.min(self.groups.len() - 1);
        for group in &mut self.groups {
            group.active = group.active.min(group.tabs.len().saturating_sub(1));
        }
    }
}

/// Qué pestañas de archivos cerrar (dentro de un grupo).
#[derive(Clone, Copy)]
pub(crate) enum CloseTabs {
    One(usize),
    Others(usize),
    RightOf(usize),
    Saved,
    All,
}

pub(crate) enum PickerKind {
    /// Nombre para un archivo o carpeta nuevos dentro de `dir`.
    NewEntry { dir: String, folder: bool },
    /// Nombre nuevo para `path`.
    Rename { path: String },
    /// Proyectos recientes; la primera fila abre el diálogo de carpetas.
    OpenProject(Vec<PathBuf>),
    OpenFile(Vec<String>),
    Commands,
    NewAgent,
    GoToLine,
}

struct ActivePicker {
    kind: PickerKind,
    view: Entity<Picker>,
    previous_focus: Option<FocusHandle>,
    _events: Subscription,
}

/// Resultado de un refresco en segundo plano para un worktree.
struct Snapshot {
    path: PathBuf,
    base: String,
    changes: Changes,
    info: BranchInfo,
    files: Option<Vec<String>>,
    status: Option<Vec<FileStatus>>,
}

pub struct Workspace {
    /// Carpeta del proyecto abierto: el worktree principal si es un repositorio git.
    pub(crate) main: Option<PathBuf>,
    /// Sin git no hay agentes ni worktrees: solo la carpeta, su terminal y sus archivos.
    pub(crate) is_repository: bool,
    pub(crate) agents: Vec<Agent>,
    pub(crate) active: usize,
    pub(crate) sidebar_visible: bool,
    pub(crate) message: Option<SharedString>,
    /// Aviso de que algo salió bien (archivos copiados...); se borra solo.
    pub(crate) notice: Option<SharedString>,
    pub(crate) _notice_timer: Task<()>,
    pub(crate) sidebar_view: SidebarView,
    pub(crate) terminal_visible: bool,
    /// Terminales abajo (como el panel de VSCode) o a la derecha.
    pub(crate) terminal_bottom: bool,
    pub(crate) commit_input: Entity<InputState>,
    /// Operación de git en curso (commit, sincronizar…), para no lanzar dos a la vez.
    pub(crate) git_busy: Option<&'static str>,
    _commit_events: Subscription,
    /// Selector del color de la barra del proyecto (ver `project_color.rs`).
    pub(crate) project_color: Entity<ColorPickerState>,
    _project_color_changes: Subscription,
    /// Guardado pendiente del color: se espera a que se deje de arrastrar el deslizador.
    _project_color_save: Task<()>,
    focus: FocusHandle,
    pub(crate) explorer_focus: FocusHandle,
    /// Desplazamiento del árbol, para llevar a la vista el archivo que se abre.
    pub(crate) tree_scroll: ScrollHandle,
    picker: Option<ActivePicker>,
    pub(crate) context_menu: Option<crate::file_menu::ContextMenu>,
    refreshing: bool,
    _poll: Task<()>,
}

type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    pub fn new(start_dir: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn_in(window, async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.background_executor().timer(REFRESH_INTERVAL).await;
                tick = tick.wrapping_add(1);
                let all = tick % FULL_REFRESH_EVERY == 0;
                let alive = this.update_in(cx, |this, window, cx| {
                    // Sin la ventana al frente solo se hace el refresco completo, más espaciado.
                    if all || window.is_window_active() {
                        this.refresh(all, window, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.confirm_close(window, cx)).unwrap_or(true)
        });

        let commit_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Mensaje (Enter hace commit)")
        });
        let commit_events =
            cx.subscribe_in(&commit_input, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.commit(window, cx);
                }
            });

        let project_color = cx.new(|cx| ColorPickerState::new(window, cx));
        // Al elegir un color se guarda para el proyecto abierto, medio segundo después: al
        // arrastrar un deslizador llegan muchos cambios seguidos y solo se guarda el último.
        let project_color_changes = cx.subscribe(&project_color, |this, _, event: &ColorPickerEvent, cx| {
            let ColorPickerEvent::Change(Some(color)) = *event else { return };
            if let Some(main) = this.main.clone() {
                this._project_color_save = cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    crate::project_color::guardar_color(&main, color);
                });
            }
            cx.notify();
        });

        let mut this = Self {
            main: None,
            is_repository: false,
            agents: Vec::new(),
            active: 0,
            sidebar_visible: true,
            message: None,
            notice: None,
            _notice_timer: Task::ready(()),
            sidebar_view: SidebarView::Files,
            terminal_visible: true,
            terminal_bottom: crate::layout::terminal_bottom(),
            commit_input,
            git_busy: None,
            _commit_events: commit_events,
            project_color,
            _project_color_changes: project_color_changes,
            _project_color_save: Task::ready(()),
            focus: cx.focus_handle(),
            explorer_focus: cx.focus_handle(),
            tree_scroll: ScrollHandle::new(),
            picker: None,
            context_menu: None,
            refreshing: false,
            _poll: poll,
        };
        match start_dir {
            Some(dir) => this.open_repository(dir, window, cx),
            // Sin proyecto que abrir: se ofrece elegir uno en cuanto aparece la ventana.
            None => cx.defer_in(window, |this, window, cx| this.open_project_picker(window, cx)),
        }
        this
    }

    // ---------------------------------------------------------------- repositorio y agentes

    /// Abre una carpeta. Si es un repositorio git, cada worktree es un agente; si no,
    /// se abre tal cual, sin agentes.
    fn open_repository(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let dir = dir.canonicalize().unwrap_or(dir);
        if !dir.is_dir() {
            self.message = Some(format!("No existe la carpeta {}", dir.display()).into());
            cx.notify();
            return;
        }
        let repository = git::main_worktree(&dir)
            .and_then(|main| git::list_worktrees(&main).map(|list| (main, list)))
            .ok();
        let (main, worktrees) = match repository {
            Some(repository) => {
                self.is_repository = true;
                repository
            }
            None => {
                self.is_repository = false;
                let folder = Worktree { path: dir.clone(), branch: None, is_main: true };
                (dir.clone(), vec![folder])
            }
        };

        let name = main.file_name().map(|n| n.to_string_lossy().into_owned());
        window.set_window_title(&format!("{} — S-IDE", name.unwrap_or_default()));
        recent::remember(&main);
        let color = crate::project_color::color_de(&main);
        self.project_color.update(cx, |state, cx| match color {
            Some(color) => state.set_value(color, window, cx),
            None => state.clear_value(window, cx),
        });
        self.main = Some(main);
        self.agents = worktrees.into_iter().map(Agent::new).collect();
        // Arranca en el worktree desde el que se abrió, si es uno de ellos.
        self.active = self
            .agents
            .iter()
            .enumerate()
            .filter(|(_, agent)| dir.starts_with(&agent.worktree.path))
            .max_by_key(|(_, agent)| agent.worktree.path.as_os_str().len())
            .map_or(0, |(index, _)| index);
        self.message = None;
        self.refreshing = false;
        self.select_agent(self.active, window, cx);
        self.refresh(true, window, cx);
        cx.notify();
    }

    /// Cmd+O: proyectos recientes, con "abrir otra carpeta" como primera opción.
    fn open_project_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let projects: Vec<PathBuf> =
            recent::load().into_iter().filter(|path| Some(path) != self.main.as_ref()).collect();
        let mut items = vec![PickerItem {
            label: "Abrir otra carpeta…".into(),
            detail: Some("elige en el Finder".into()),
        }];
        items.extend(projects.iter().map(|path| PickerItem {
            label: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
                .into(),
            detail: Some(recent::display(path).into()),
        }));
        self.open_picker(
            PickerKind::OpenProject(projects),
            "Abrir proyecto…",
            items,
            None,
            window,
            cx,
        );
    }

    fn switch_project(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self.dirty_editors(cx);
        self.guard(
            dirty,
            window,
            cx,
            Box::new(move |this, window, cx| this.open_repository(dir, window, cx)),
        );
    }

    fn prompt_open_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Abrir".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            this.update_in(cx, |this, window, cx| this.switch_project(dir, window, cx)).ok();
        })
        .detach();
    }

    /// Abre Terminal.app en la carpeta del agente activo (o del proyecto), como el
    /// "Nueva terminal externa" de VSCode (⇧⌘C).
    fn open_external_terminal(&mut self, cx: &mut Context<Self>) {
        let dir = self.active_agent().map(|agent| agent.worktree.path.clone()).or(self.main.clone());
        let Some(dir) = dir else {
            self.message = Some("Abre un proyecto para abrir una terminal externa".into());
            cx.notify();
            return;
        };
        let opened = std::process::Command::new("open")
            .args(["-a", "Terminal"])
            .arg(&dir)
            .status()
            .is_ok_and(|status| status.success());
        if !opened {
            self.message = Some("No se pudo abrir Terminal.app".into());
            cx.notify();
        }
    }

    pub(crate) fn active_agent(&self) -> Option<&Agent> {
        self.agents.get(self.active)
    }

    pub(crate) fn select_agent(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let is_repository = self.is_repository;
        let Some(agent) = self.agents.get_mut(index) else { return };
        self.active = index;
        if agent.terminals.is_empty() {
            let cwd = agent.worktree.path.clone();
            let group = Self::terminal_group(cwd, window, cx);
            let agent = &mut self.agents[index];
            agent.terminals.push(group);
            agent.active_terminal = 0;
        }
        let agent = &mut self.agents[index];
        if agent.files.is_empty() {
            // Listado inmediato para que el explorador no aparezca vacío.
            agent.files = git::project_files(&agent.worktree.path, is_repository);
        }
        self.focus_terminal(window, cx);
        self.refresh(false, window, cx);
        cx.notify();
    }

    pub(crate) fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_agent().and_then(Agent::active_terminals) {
            Some(terminals) => {
                if !self.terminal_visible {
                    self.terminal_visible = true;
                    cx.notify();
                }
                terminals.focus_handle(cx).focus(window, cx)
            }
            None => self.focus.focus(window, cx),
        }
    }

    fn terminal_group(cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> TerminalGroup {
        let view = cx.new(|cx| TerminalTabs::new(cwd, window, cx));
        let events = cx.subscribe_in(&view, window, Self::on_terminals_emptied);
        TerminalGroup { view, _events: events }
    }

    /// Se cerró la última terminal de una división: la división desaparece si hay otras.
    fn on_terminals_emptied(
        &mut self,
        view: &Entity<TerminalTabs>,
        _: &TerminalTabsEmptied,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.active;
        for (index, agent) in self.agents.iter_mut().enumerate() {
            let Some(position) = agent.terminals.iter().position(|group| &group.view == view)
            else {
                continue;
            };
            if agent.terminals.len() > 1 {
                agent.terminals.remove(position);
                if agent.active_terminal >= position {
                    agent.active_terminal = agent.active_terminal.saturating_sub(1);
                }
                if index == active {
                    self.focus_terminal(window, cx);
                }
                cx.notify();
            }
            return;
        }
    }

    /// Abre una división nueva de terminales a la derecha de la que tiene el foco.
    fn split_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get(self.active) else { return };
        let focused = agent
            .terminals
            .iter()
            .position(|group| group.view.focus_handle(cx).contains_focused(window, cx));
        let at = focused.unwrap_or(agent.active_terminal).min(agent.terminals.len());
        let cwd = agent.worktree.path.clone();
        let group = Self::terminal_group(cwd, window, cx);
        let agent = &mut self.agents[self.active];
        let at = (at + 1).min(agent.terminals.len());
        agent.terminals.insert(at, group);
        agent.active_terminal = at;
        self.focus_terminal(window, cx);
        cx.notify();
    }

    /// Nueva pestaña de terminal en la división activa.
    pub(crate) fn new_terminal_in(
        &mut self,
        dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_agent().is_some_and(|agent| agent.terminals.is_empty()) {
            self.select_agent(self.active, window, cx);
            return;
        }
        if let Some(terminals) = self.active_agent().and_then(Agent::active_terminals) {
            self.terminal_visible = true;
            terminals.update(cx, |terminals, cx| match dir {
                Some(dir) => terminals.add_in(dir, window, cx),
                None => terminals.add(window, cx),
            });
        }
    }

    /// Recalcula en segundo plano los cambios y archivos (del agente activo, o de todos
    /// junto con la lista de worktrees).
    pub(crate) fn refresh(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(main) = self.main.clone() else { return };
        if self.refreshing {
            return;
        }
        let is_repository = self.is_repository;
        let active_path = self.active_agent().map(|agent| agent.worktree.path.clone());
        let targets: Vec<Worktree> = match self.active_agent() {
            Some(agent) if !all => vec![agent.worktree.clone()],
            _ => self.agents.iter().map(|agent| agent.worktree.clone()).collect(),
        };
        self.refreshing = true;

        cx.spawn_in(window, async move |this, cx| {
            let work_main = main.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let list = if all && is_repository {
                        git::list_worktrees(&work_main).ok()
                    } else {
                        None
                    };
                    let targets = list.clone().unwrap_or(targets);
                    let snapshots: Vec<Snapshot> = targets
                        .iter()
                        .map(|worktree| {
                            let (base, changes) = if is_repository {
                                let base = git::base_commit(&work_main, worktree);
                                let changes =
                                    git::changes(&worktree.path, &base).unwrap_or_default();
                                (base, changes)
                            } else {
                                ("HEAD".to_string(), Changes::default())
                            };
                            let info = match is_repository {
                                true => git::branch_info(&worktree.path),
                                false => BranchInfo::default(),
                            };
                            // El árbol de archivos solo hace falta para el agente a la vista.
                            let is_active = Some(&worktree.path) == active_path.as_ref();
                            let files = is_active
                                .then(|| git::project_files(&worktree.path, is_repository));
                            let status = (is_active && is_repository)
                                .then(|| git::status(&worktree.path).unwrap_or_default());
                            Snapshot { path: worktree.path.clone(), base, changes, info, files, status }
                        })
                        .collect();
                    (list, snapshots)
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.refreshing = false;
                // Si mientras tanto se abrió otro repositorio, el resultado ya no aplica.
                if this.main.as_ref() == Some(&main) {
                    this.apply_refresh(result.0, result.1, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_refresh(
        &mut self,
        list: Option<Vec<Worktree>>,
        snapshots: Vec<Snapshot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        let mut status_changed = false;

        if let Some(list) = list {
            let current: Vec<&Worktree> = self.agents.iter().map(|a| &a.worktree).collect();
            if current != list.iter().collect::<Vec<_>>() {
                let active_path = self.active_agent().map(|a| a.worktree.path.clone());
                let mut old: Vec<Agent> = std::mem::take(&mut self.agents);
                self.agents = list
                    .into_iter()
                    .map(|worktree| {
                        match old.iter().position(|a| a.worktree.path == worktree.path) {
                            Some(index) => {
                                let mut agent = old.swap_remove(index);
                                agent.worktree = worktree;
                                agent
                            }
                            None => Agent::new(worktree),
                        }
                    })
                    .collect();
                let kept = active_path
                    .and_then(|path| self.agents.iter().position(|a| a.worktree.path == path));
                match kept {
                    Some(index) => self.active = index,
                    // El worktree activo desapareció (lo borraron desde fuera).
                    None => self.select_agent(0, window, cx),
                }
                changed = true;
            }
        }

        for snapshot in snapshots {
            let Some(agent) =
                self.agents.iter_mut().find(|a| a.worktree.path == snapshot.path)
            else {
                continue;
            };
            if agent.base != snapshot.base || agent.changes != snapshot.changes {
                agent.base = snapshot.base;
                agent.changes = snapshot.changes;
                changed = true;
            }
            if agent.info != snapshot.info {
                // Otra rama u otro remoto: el pull request anterior ya no corresponde.
                if agent.info.branch != snapshot.info.branch {
                    agent.pull_request = None;
                    agent.pull_request_checked = None;
                }
                agent.info = snapshot.info;
                changed = true;
            }
            if let Some(files) = snapshot.files.filter(|files| *files != agent.files) {
                agent.files = files;
                agent.prune_empty_dirs();
                changed = true;
            }
            if let Some(status) = snapshot.status.filter(|status| *status != agent.status) {
                agent.status = status;
                status_changed = true;
                changed = true;
            }
        }

        self.check_pull_request(cx);

        // Los archivos abiertos que un agente modificó en disco se recargan solos.
        // Los diffs abiertos se recalculan cuando cambia el estado de git.
        if let Some(agent) = self.active_agent() {
            for tab in agent.tabs() {
                match &tab.view {
                    TabView::Editor(pane) => {
                        pane.update(cx, |pane, cx| pane.reload_if_changed(window, cx))
                    }
                    TabView::Diff(diff) if status_changed => diff.update(cx, |diff, cx| diff.reload(cx)),
                    TabView::Diff(_) | TabView::Markdown(_) => {}
                }
            }
        }
        self.sync_previews(None, cx);

        if changed {
            cx.notify();
        }
    }

    /// Pregunta a GitHub (con `gh`) por el pull request de la rama del agente activo.
    fn check_pull_request(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let recent =
            agent.pull_request_checked.is_some_and(|at| at.elapsed() < PULL_REQUEST_INTERVAL);
        if agent.info.github.is_none() || agent.info.branch.is_none() || recent {
            return;
        }
        agent.pull_request_checked = Some(Instant::now());
        let path = agent.worktree.path.clone();
        let branch = agent.info.branch.clone();
        cx.spawn(async move |this, cx| {
            let work_path = path.clone();
            let pull_request = cx
                .background_executor()
                .spawn(async move { git::pull_request(&work_path) })
                .await;
            this.update(cx, |this, cx| {
                let agent = this.agents.iter_mut().find(|agent| agent.worktree.path == path);
                // Si mientras tanto cambió de rama, la respuesta ya no vale.
                if let Some(agent) = agent.filter(|agent| agent.info.branch == branch) {
                    if agent.pull_request != pull_request {
                        agent.pull_request = pull_request;
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn start_new_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_repository {
            self.message =
                Some("Los agentes necesitan un repositorio git: aquí no hay worktrees".into());
            cx.notify();
            return;
        }
        self.open_picker(
            PickerKind::NewAgent,
            "Nombre del agente (será el nombre de la rama)",
            Vec::new(),
            Some("Enter crea la rama y su worktree a partir del HEAD del principal · Esc cancela"),
            window,
            cx,
        );
    }

    fn create_agent(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(main) = self.main.clone() else { return };
        let Some(branch) = git::branch_name(name) else {
            self.message = Some("Ese nombre no sirve como nombre de rama".into());
            cx.notify();
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { git::add_worktree(&main, &branch) })
                .await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(worktree) => {
                    this.message = None;
                    this.agents.push(Agent::new(worktree));
                    this.select_agent(this.agents.len() - 1, window, cx);
                }
                Err(error) => {
                    this.message = Some(format!("No se pudo crear el agente: {error}").into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Cierra un agente: tras confirmar, borra su worktree (la rama se conserva).
    pub(crate) fn close_agent(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(main), Some(agent)) = (self.main.clone(), self.agents.get(index)) else {
            return;
        };
        if agent.worktree.is_main {
            self.message = Some("El worktree principal no se puede cerrar".into());
            cx.notify();
            return;
        }
        let path = agent.worktree.path.clone();
        let name = agent.worktree.name();
        let unsaved = agent.tabs().any(|tab| tab.is_dirty(cx));

        cx.spawn_in(window, async move |this, cx| {
            let check_path = path.clone();
            let dirty = cx
                .background_executor()
                .spawn(async move { git::is_dirty(&check_path).unwrap_or(true) })
                .await;
            let detail = if dirty || unsaved {
                "Tiene cambios sin commit que se van a PERDER. La rama y sus commits se conservan."
            } else {
                "No tiene cambios sin commit. La rama y sus commits se conservan."
            };
            let level = if dirty || unsaved { PromptLevel::Critical } else { PromptLevel::Warning };
            let Ok(answer) = this.update_in(cx, |_, window, cx| {
                window.prompt(
                    level,
                    &format!("¿Borrar el worktree del agente «{name}»?"),
                    Some(detail),
                    &["Borrar worktree", "Cancelar"],
                    cx,
                )
            }) else {
                return;
            };
            if answer.await != Ok(0) {
                return;
            }
            let remove_path = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { git::remove_worktree(&main, &remove_path, dirty) })
                .await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(()) => {
                    this.message = None;
                    if let Some(index) = this.agents.iter().position(|a| a.worktree.path == path) {
                        this.agents.remove(index);
                        let next = if this.active >= index {
                            this.active.saturating_sub(1)
                        } else {
                            this.active
                        };
                        this.select_agent(next, window, cx);
                    }
                }
                Err(error) => {
                    this.message = Some(format!("No se pudo borrar el worktree: {error}").into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---------------------------------------------------------------- archivos abiertos

    /// Abre un archivo del agente activo en el grupo activo, o activa la pestaña que ya lo
    /// tiene en ese grupo.
    pub(crate) fn open_file(&mut self, relative: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get(self.active) else { return };
        let group = agent.active_group;
        let existing =
            agent.groups[group].tabs.iter().position(|tab| tab.key(cx) == relative);
        if let Some(index) = existing {
            self.activate_editor(group, index, window, cx);
            return;
        }
        match self.editor_tab(relative, window, cx) {
            Ok(tab) => {
                self.message = None;
                self.push_tab(group, tab, window, cx);
            }
            Err(error) => {
                self.message = Some(error.to_string().into());
                cx.notify();
            }
        }
    }

    fn editor_tab(
        &mut self,
        relative: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<OpenTab> {
        let agent = self.active_agent().ok_or_else(|| anyhow::anyhow!("no hay proyecto abierto"))?;
        let path = agent.worktree.path.join(&relative);
        let pane = EditorPane::open(path, relative, window, cx)?;
        let events = cx.subscribe_in(&pane, window, Self::on_editor_event);
        Ok(OpenTab { view: TabView::Editor(pane), _events: events })
    }

    fn diff_tab(
        &mut self,
        path: String,
        staged: bool,
        untracked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<OpenTab> {
        let root = self.active_agent()?.worktree.path.clone();
        let diff = cx.new(|cx| DiffView::new(root, path, staged, untracked, cx));
        let events = cx.subscribe_in(&diff, window, |this, _, event: &DiffEvent, window, cx| {
            match event {
                DiffEvent::OpenFile(path) => this.open_file(path.clone(), window, cx),
            }
        });
        Some(OpenTab { view: TabView::Diff(diff), _events: events })
    }

    /// Abre (o activa) el diff de un archivo en el grupo activo.
    pub(crate) fn open_diff(
        &mut self,
        path: String,
        staged: bool,
        untracked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.agents.get(self.active) else { return };
        let group = agent.active_group;
        let key = format!("diff:{}:{}", if staged { "index" } else { "work" }, path);
        let existing = agent.groups[group].tabs.iter().position(|tab| tab.key(cx) == key);
        if let Some(index) = existing {
            if let Some(TabView::Diff(diff)) =
                self.agents[self.active].groups[group].tabs.get(index).map(|tab| &tab.view)
            {
                diff.update(cx, |diff, cx| diff.reload(cx));
            }
            self.activate_editor(group, index, window, cx);
            return;
        }
        if let Some(tab) = self.diff_tab(path, staged, untracked, window, cx) {
            self.push_tab(group, tab, window, cx);
        }
    }

    fn preview_tab(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) -> Option<OpenTab> {
        let agent = self.active_agent()?;
        let root = agent.worktree.path.clone();
        let text = agent
            .tabs()
            .filter_map(OpenTab::editor)
            .find(|pane| pane.read(cx).relative_path() == path)
            .map(|pane| pane.read(cx).text(cx));
        let preview = cx.new(|cx| MarkdownView::new(root, path, text, cx));
        let events = cx.subscribe_in(&preview, window, |this, _, event: &MarkdownEvent, window, cx| {
            match event {
                MarkdownEvent::OpenSource(path) => this.open_file(path.clone(), window, cx),
                MarkdownEvent::OpenLink(path) if markdown_view::is_markdown(path) => {
                    this.open_preview(path.clone(), false, window, cx)
                }
                MarkdownEvent::OpenLink(path) => this.open_file(path.clone(), window, cx),
            }
        });
        Some(OpenTab { view: TabView::Markdown(preview), _events: events })
    }

    /// Abre (o activa) la vista previa de un Markdown: en el grupo activo, o en el de al
    /// lado (⌘K V), que se crea si no hay.
    pub(crate) fn open_preview(
        &mut self,
        path: String,
        to_side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.agents.get(self.active) else { return };
        let mut group = agent.active_group;
        if to_side {
            group += 1;
            if group >= agent.groups.len() {
                let Some(tab) = self.preview_tab(path, window, cx) else { return };
                let agent = &mut self.agents[self.active];
                agent.groups.push(EditorGroup { tabs: vec![tab], active: 0 });
                self.activate_editor(group, 0, window, cx);
                return;
            }
        }
        let key = markdown_view::key(&path);
        let existing =
            self.agents[self.active].groups[group].tabs.iter().position(|tab| tab.key(cx) == key);
        if let Some(index) = existing {
            self.activate_editor(group, index, window, cx);
            return;
        }
        if let Some(tab) = self.preview_tab(path, window, cx) {
            self.push_tab(group, tab, window, cx);
        }
    }

    /// ⇧⌘V / ⌘K V sobre la pestaña activa: de un Markdown a su vista previa, y de la vista
    /// previa de vuelta al texto.
    fn toggle_preview(&mut self, to_side: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_agent().and_then(|agent| agent.active_file()) else { return };
        let path = tab.path(cx);
        let is_preview = matches!(tab.view, TabView::Markdown(_));
        match is_preview {
            true if !to_side => self.open_file(path, window, cx),
            _ if markdown_view::is_markdown(&path) => self.open_preview(path, to_side, window, cx),
            _ => {
                self.message = Some("La vista previa es para archivos Markdown (.md)".into());
                cx.notify();
            }
        }
    }

    /// Lleva a las vistas previas abiertas el texto de su editor, o el del disco si el
    /// archivo no está abierto. Con `only`, solo las de ese archivo.
    fn sync_previews(&mut self, only: Option<&str>, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let previews: Vec<Entity<MarkdownView>> = agent
            .tabs()
            .filter_map(|tab| match &tab.view {
                TabView::Markdown(preview) => Some(preview.clone()),
                _ => None,
            })
            .filter(|preview| only.is_none_or(|path| preview.read(cx).path() == path))
            .collect();
        for preview in previews {
            let path = preview.read(cx).path().to_string();
            let text = agent
                .tabs()
                .filter_map(OpenTab::editor)
                .find(|pane| pane.read(cx).relative_path() == path)
                .map(|pane| pane.read(cx).text(cx));
            preview.update(cx, |preview, cx| match text {
                Some(text) => preview.set_text(text, cx),
                None => preview.reload_from_disk(cx),
            });
        }
    }

    fn push_tab(&mut self, group: usize, tab: OpenTab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let Some(target) = agent.groups.get_mut(group) else { return };
        target.tabs.push(tab);
        let index = target.tabs.len() - 1;
        self.activate_editor(group, index, window, cx);
    }

    /// Abre un archivo por su ruta absoluta y lleva el cursor a una posición. Si está
    /// fuera del proyecto (una dependencia, la biblioteca estándar) se abre igualmente.
    pub(crate) fn open_location(
        &mut self,
        path: PathBuf,
        position: gpui_kit::component::input::Position,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.active_agent() else { return };
        let relative = match path.strip_prefix(&agent.worktree.path) {
            Ok(relative) => relative.to_string_lossy().into_owned(),
            Err(_) => path.to_string_lossy().into_owned(),
        };
        self.open_file(relative.clone(), window, cx);
        let pane = self
            .active_agent()
            .and_then(Agent::active_editor)
            .filter(|pane| pane.read(cx).relative_path() == relative);
        if let Some(pane) = pane {
            pane.update(cx, |pane, cx| pane.go_to_position(position, window, cx));
        }
    }

    pub(crate) fn activate_editor(
        &mut self,
        group: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let Some(target) = agent.groups.get_mut(group) else { return };
        let Some(tab) = target.tabs.get(index) else { return };
        target.active = index;
        agent.active_group = group;

        // El explorador sigue al archivo activo, expandiendo sus carpetas.
        let relative = tab.path(cx);
        let focus = tab.focus_handle(cx);
        // Un archivo fuera del proyecto (una dependencia) no está en el árbol.
        if !relative.starts_with('/') {
            agent.expanded.extend(explorer::ancestors(&relative));
        }
        let row = explorer::visible_rows(&agent.tree_entries(), &agent.expanded)
            .iter()
            .position(|row| row.path == relative);
        if let Some(row) = row {
            self.tree_scroll.scroll_to_item(row);
        }
        agent.tree_selected = Some(relative);

        focus.focus(window, cx);
        cx.notify();
    }

    /// Marca un grupo como activo (al hacer clic dentro de él) sin mover el foco.
    pub(crate) fn set_active_group(&mut self, group: usize, cx: &mut Context<Self>) {
        if let Some(agent) = self.agents.get_mut(self.active)
            && agent.active_group != group
            && group < agent.groups.len()
        {
            agent.active_group = group;
            cx.notify();
        }
    }

    pub(crate) fn set_active_terminal(&mut self, group: usize, cx: &mut Context<Self>) {
        if let Some(agent) = self.agents.get_mut(self.active)
            && agent.active_terminal != group
            && group < agent.terminals.len()
        {
            agent.active_terminal = group;
            cx.notify();
        }
    }

    pub(crate) fn close_editor(
        &mut self,
        group: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_editors(group, CloseTabs::One(index), window, cx);
    }

    /// Cierra pestañas de un grupo. Si alguna tiene cambios sin guardar, pregunta una sola
    /// vez por todas. Un grupo que se queda vacío desaparece (si hay otros).
    pub(crate) fn close_editors(
        &mut self,
        group: usize,
        which: CloseTabs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.active_agent().and_then(|agent| agent.groups.get(group)) else {
            return;
        };
        let closing: Vec<EntityId> = target
            .tabs
            .iter()
            .enumerate()
            .filter(|(index, tab)| match which {
                CloseTabs::One(target) => *index == target,
                CloseTabs::Others(target) => *index != target,
                CloseTabs::RightOf(target) => *index > target,
                CloseTabs::Saved => !tab.is_dirty(cx),
                CloseTabs::All => true,
            })
            .map(|(_, tab)| tab.id())
            .collect();
        if closing.is_empty() {
            return;
        }
        let dirty = target
            .tabs
            .iter()
            .filter(|tab| closing.contains(&tab.id()))
            .filter_map(|tab| tab.editor().filter(|pane| pane.read(cx).is_dirty()).cloned())
            .collect();
        self.guard(
            dirty,
            window,
            cx,
            Box::new(move |this, window, cx| {
                this.remove_tabs(&closing, window, cx);
            }),
        );
    }

    /// Quita pestañas (de cualquier grupo del agente activo) y deja el foco en un sitio
    /// sensato.
    pub(crate) fn remove_tabs(&mut self, ids: &[EntityId], window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let active = agent.active_file().map(OpenTab::id);
        for group in &mut agent.groups {
            // La pestaña activa se conserva si sobrevive; si no, la más cercana.
            let current = group.active_tab().map(OpenTab::id);
            let previous = group.active;
            group.tabs.retain(|tab| !ids.contains(&tab.id()));
            group.active = current
                .and_then(|id| group.tabs.iter().position(|tab| tab.id() == id))
                .unwrap_or_else(|| previous.min(group.tabs.len().saturating_sub(1)));
        }
        agent.prune_groups();
        let still_active = active.is_some_and(|id| agent.tabs().any(|tab| tab.id() == id));
        let (group, index) = (agent.active_group, agent.groups[agent.active_group].active);
        let empty = agent.groups[group].tabs.is_empty();
        if empty && self.terminal_visible {
            self.focus_terminal(window, cx);
        } else if empty {
            self.focus.focus(window, cx);
        } else if !still_active {
            self.activate_editor(group, index, window, cx);
        }
        cx.notify();
    }

    /// Abre la pestaña indicada (o la activa) también en un grupo nuevo a la derecha.
    pub(crate) fn split_editor(
        &mut self,
        group: usize,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.active_agent().and_then(|agent| agent.groups.get(group)) else {
            return;
        };
        let Some(tab) = source.tabs.get(index.unwrap_or(source.active)) else { return };
        let copy = match &tab.view {
            TabView::Editor(pane) => {
                let relative = pane.read(cx).relative_path().to_string();
                self.editor_tab(relative, window, cx).ok()
            }
            TabView::Diff(diff) => {
                let diff = diff.read(cx);
                let (path, staged, untracked) = (diff.path().to_string(), diff.staged(), diff.untracked());
                self.diff_tab(path, staged, untracked, window, cx)
            }
            TabView::Markdown(preview) => {
                let path = preview.read(cx).path().to_string();
                self.preview_tab(path, window, cx)
            }
        };
        let Some(copy) = copy else { return };
        let agent = &mut self.agents[self.active];
        let at = (group + 1).min(agent.groups.len());
        agent.groups.insert(at, EditorGroup { tabs: vec![copy], active: 0 });
        self.activate_editor(at, 0, window, cx);
    }

    /// Arrastrar una pestaña a otro grupo la mueve allí.
    pub(crate) fn move_tab(
        &mut self,
        from_group: usize,
        index: usize,
        to_group: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from_group == to_group {
            return;
        }
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        if to_group >= agent.groups.len() || index >= agent.groups.get(from_group).map_or(0, |g| g.tabs.len()) {
            return;
        }
        let key = agent.groups[from_group].tabs[index].key(cx);
        // Si el destino ya lo tiene abierto, basta con activarlo allí.
        if let Some(existing) = agent.groups[to_group].tabs.iter().position(|tab| tab.key(cx) == key) {
            self.activate_editor(to_group, existing, window, cx);
            return;
        }
        let tab = agent.groups[from_group].tabs.remove(index);
        let id = tab.id();
        agent.groups[to_group].tabs.push(tab);
        agent.prune_groups();
        let found = agent.groups.iter().enumerate().find_map(|(group, g)| {
            g.tabs.iter().position(|tab| tab.id() == id).map(|index| (group, index))
        });
        if let Some((group, index)) = found {
            self.activate_editor(group, index, window, cx);
        }
    }

    fn cycle_editor(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let group = agent.active_group;
        let target = &agent.groups[group];
        let count = target.tabs.len() as isize;
        if count > 0 {
            let next = (target.active as isize + step).rem_euclid(count) as usize;
            self.activate_editor(group, next, window, cx);
        }
    }

    /// Pasa el foco al grupo del editor siguiente o anterior.
    fn cycle_group(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let count = agent.groups.len() as isize;
        let next = (agent.active_group as isize + step).rem_euclid(count) as usize;
        let index = agent.groups[next].active;
        if agent.groups[next].tabs.is_empty() {
            self.set_active_group(next, cx);
        } else {
            self.activate_editor(next, index, window, cx);
        }
    }

    fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_agent().and_then(|agent| agent.active_file()) {
            tab.focus_handle(cx).focus(window, cx);
        }
    }

    fn on_editor_event(
        &mut self,
        pane: &Entity<EditorPane>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorEvent::Edited => {
                let path = pane.read(cx).relative_path().to_string();
                if markdown_view::is_markdown(&path) {
                    self.sync_previews(Some(&path), cx);
                }
            }
            EditorEvent::DirtyChanged => {
                // Al guardar, los cambios del agente se actualizan enseguida.
                self.refresh(false, window, cx);
                cx.notify();
            }
            EditorEvent::GoToLineRequested => self.open_picker(
                PickerKind::GoToLine,
                "Número de línea",
                Vec::new(),
                Some("Enter va a la línea · Esc cancela"),
                window,
                cx,
            ),
            EditorEvent::DiagnosticsChanged => cx.notify(),
            EditorEvent::OpenLocation { path, position } => {
                self.open_location(path.clone(), *position, window, cx)
            }
            EditorEvent::Failed(message) => {
                self.message = Some(message.clone().into());
                cx.notify();
            }
        }
    }

    // ---------------------------------------------------------------- explorador

    /// Clic (o Enter) sobre una fila del explorador.
    pub(crate) fn activate_tree_row(
        &mut self,
        path: String,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        agent.tree_selected = Some(path.clone());
        if is_dir {
            if !agent.expanded.remove(&path) {
                agent.expanded.insert(path);
            }
            cx.notify();
        } else {
            self.open_file(path, window, cx);
        }
    }

    fn move_in_tree(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let rows = explorer::visible_rows(&agent.tree_entries(), &agent.expanded);
        if rows.is_empty() {
            return;
        }
        let current =
            agent.tree_selected.as_ref().and_then(|s| rows.iter().position(|r| r.path == *s));
        let next = match current {
            Some(index) => (index as isize + step).clamp(0, rows.len() as isize - 1) as usize,
            None => 0,
        };
        agent.tree_selected = Some(rows[next].path.clone());
        cx.notify();
    }

    /// Flecha izquierda / derecha: contraer o expandir la carpeta resaltada.
    fn set_tree_expanded(&mut self, expand: bool, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.get_mut(self.active) else { return };
        let Some(selected) = agent.tree_selected.clone() else { return };
        let is_dir = agent.files.iter().any(|file| {
            file.strip_prefix(selected.as_str()).is_some_and(|rest| rest.starts_with('/'))
        });
        if is_dir && expand {
            agent.expanded.insert(selected);
        } else if is_dir && agent.expanded.remove(&selected) {
            // Se contrajo.
        } else if !expand {
            // En un archivo o carpeta ya contraída: sube a la carpeta que lo contiene.
            if let Some(parent) = explorer::ancestors(&selected).last() {
                agent.tree_selected = Some(parent);
            }
        }
        cx.notify();
    }

    fn rename_tree_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_agent().and_then(|agent| agent.tree_selected.clone()) else {
            return;
        };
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

    fn open_tree_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let Some(selected) = agent.tree_selected.clone() else { return };
        let is_dir = !agent.files.contains(&selected);
        self.activate_tree_row(selected, is_dir, window, cx);
    }

    // ---------------------------------------------------------------- cambios sin guardar

    fn dirty_editors(&self, cx: &App) -> Vec<Entity<EditorPane>> {
        self.agents
            .iter()
            .flat_map(|agent| agent.tabs())
            .filter_map(OpenTab::editor)
            .filter(|pane| pane.read(cx).is_dirty())
            .cloned()
            .collect()
    }

    /// Ejecuta `then` tras resolver (guardar o descartar) los cambios de esos editores.
    fn guard(
        &mut self,
        dirty: Vec<Entity<EditorPane>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        if dirty.is_empty() {
            then(self, window, cx);
            return;
        }
        let names: Vec<String> =
            dirty.iter().map(|pane| pane.read(cx).relative_path().to_string()).collect();
        let answer = window.prompt(
            PromptLevel::Warning,
            "Hay cambios sin guardar",
            Some(&names.join("\n")),
            &["Guardar", "Descartar", "Cancelar"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(choice) = answer.await else { return };
            this.update_in(cx, |this, window, cx| {
                match choice {
                    0 => {
                        for pane in &dirty {
                            pane.update(cx, |pane, cx| pane.save(cx));
                        }
                        // Si algún guardado falló, no se sigue: se perdería el texto.
                        if dirty.iter().any(|pane| pane.read(cx).is_dirty()) {
                            return;
                        }
                    }
                    1 => {}
                    _ => return,
                }
                then(this, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Devuelve `true` si se puede cerrar ya; si no, pregunta y cierra después.
    fn confirm_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dirty = self.dirty_editors(cx);
        if dirty.is_empty() {
            return true;
        }
        self.guard(dirty, window, cx, Box::new(|_, _, cx| cx.quit()));
        false
    }

    /// Como `confirm_quit`, pero al cerrar solo esta ventana: con varias abiertas (⇧⌘N),
    /// cerrar una no debe salir de la aplicación entera.
    fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dirty = self.dirty_editors(cx);
        if dirty.is_empty() {
            return true;
        }
        self.guard(dirty, window, cx, Box::new(|_, window, _| window.remove_window()));
        false
    }

    // ---------------------------------------------------------------- selector rápido

    pub(crate) fn open_picker(
        &mut self,
        kind: PickerKind,
        placeholder: &str,
        items: Vec<PickerItem>,
        hint: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous_focus = match self.picker.take() {
            Some(picker) => picker.previous_focus,
            None => window.focused(cx),
        };
        let view = cx.new(|cx| Picker::new(placeholder, items, hint, window, cx));
        let events = cx.subscribe_in(&view, window, Self::on_picker_event);
        view.update(cx, |picker, cx| picker.focus_input(window, cx));
        self.picker = Some(ActivePicker { kind, view, previous_focus, _events: events });
        // Se repite tras el siguiente pintado, cuando el campo ya existe en pantalla.
        cx.defer_in(window, |this, window, cx| {
            if let Some(picker) = &this.picker {
                let view = picker.view.clone();
                view.update(cx, |picker, cx| picker.focus_input(window, cx));
            }
        });
        cx.notify();
    }

    pub(crate) fn set_picker_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.picker.as_ref().map(|picker| picker.view.clone()) {
            view.update(cx, |picker, cx| picker.set_text(text, window, cx));
        }
    }

    fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<PickerKind> {
        let picker = self.picker.take()?;
        match picker.previous_focus {
            Some(focus) => focus.focus(window, cx),
            None => self.focus_terminal(window, cx),
        }
        cx.notify();
        Some(picker.kind)
    }

    fn on_picker_event(
        &mut self,
        _: &Entity<Picker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let PickerEvent::Confirm { index, query } = event else {
            self.dismiss_picker(window, cx);
            return;
        };
        let Some(kind) = self.dismiss_picker(window, cx) else { return };
        match kind {
            PickerKind::OpenProject(projects) => match index {
                Some(0) => self.prompt_open_repository(window, cx),
                Some(index) => {
                    if let Some(dir) = projects.get(index - 1) {
                        self.switch_project(dir.clone(), window, cx);
                    }
                }
                None => {}
            },
            PickerKind::OpenFile(files) => {
                if let Some(file) = index.and_then(|index| files.get(index)) {
                    self.open_file(file.clone(), window, cx);
                }
            }
            PickerKind::Commands => {
                if let Some((_, _, action)) =
                    index.and_then(|index| keymap::commands().into_iter().nth(index))
                {
                    window.dispatch_action(action, cx);
                }
            }
            PickerKind::NewAgent => self.create_agent(query, window, cx),
            PickerKind::NewEntry { dir, folder } => self.create_entry(dir, folder, query, window, cx),
            PickerKind::Rename { path } => self.rename_entry(path, query, cx),
            PickerKind::GoToLine => {
                let pane = self.active_agent().and_then(Agent::active_editor);
                if let (Some(pane), Ok(line)) = (pane, query.trim().parse::<usize>()) {
                    pane.update(cx, |pane, cx| pane.go_to_line(line, window, cx));
                }
            }
        }
    }

    fn open_file_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.active_agent() else { return };
        let files = agent.files.clone();
        let items = files
            .iter()
            .map(|file| PickerItem { label: file.clone().into(), detail: None })
            .collect();
        self.open_picker(PickerKind::OpenFile(files), "Ir a archivo…", items, None, window, cx);
    }

    fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = keymap::commands()
            .into_iter()
            .map(|(label, keys, _)| PickerItem {
                label: label.into(),
                detail: (!keys.is_empty()).then(|| keys.into()),
            })
            .collect();
        self.open_picker(PickerKind::Commands, "Escribe un comando…", items, None, window, cx);
    }

    /// Grupo e índice de la pestaña activa.
    pub(crate) fn active_tab_position(&self) -> Option<(usize, usize)> {
        let agent = self.active_agent()?;
        let group = agent.groups.get(agent.active_group)?;
        (!group.tabs.is_empty()).then_some((agent.active_group, group.active))
    }

    /// Las divisiones de terminales del agente activo, lado a lado.
    fn render_terminals(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.active_agent().filter(|agent| !agent.terminals.is_empty()) else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .border_l_1()
                .border_color(rgb(0x2b2b2b))
                .text_color(rgb(0x858585))
                .child("Cmd+O abre un proyecto")
                .into_any_element();
        };
        let wrap = |index: usize, view: &Entity<TerminalTabs>, cx: &mut Context<Self>| {
            div()
                .size_full()
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                    this.set_active_terminal(index, cx)
                }))
                .child(view.clone())
        };
        if agent.terminals.len() == 1 {
            return wrap(0, &agent.terminals[0].view, cx).into_any_element();
        }
        // El id incluye cuántas hay, para repartir el espacio de nuevo al dividir.
        let mut group = h_resizable(SharedString::from(format!(
            "terminals-{}-{}",
            self.active,
            agent.terminals.len()
        )));
        for (index, terminals) in agent.terminals.iter().enumerate() {
            group = group.child(
                resizable_panel()
                    .size_range(px(160.0)..Pixels::MAX)
                    .child(wrap(index, &terminals.view, cx)),
            );
        }
        group.into_any_element()
    }

    fn select_numbered(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        if number <= self.agents.len() {
            self.select_agent(number - 1, window, cx);
        }
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let terminals = self.render_terminals(cx);

        let picker = self.picker.as_ref().map(|picker| {
            // Fondo a pantalla completa: un clic fuera del selector lo cierra.
            div()
                .id("picker-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .justify_center()
                .pt(px(72.0))
                .bg(gpui::black().opacity(0.25))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.dismiss_picker(window, cx);
                    }),
                )
                .child(
                    div()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(picker.view.clone()),
                )
        });

        macro_rules! select_agent {
            ($root:expr, $($action:ident => $number:expr),*) => {
                $root$(.on_action(cx.listener(|this, _: &$action, window, cx| {
                    this.select_numbered($number, window, cx)
                })))*
            };
        }

        let root = div()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x1f1f1f))
            .text_color(rgb(0xcccccc))
            .font_family(".SystemUIFont")
            .text_size(px(13.0))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.confirm_quit(window, cx) {
                    cx.quit();
                }
            }))
            .on_action(cx.listener(|this, _: &OpenRepository, window, cx| {
                this.open_project_picker(window, cx)
            }))
            .capture_action(cx.listener(
                |this, _: &gpui_kit::component::input::Escape, window, cx| {
                    if this.picker.is_some() {
                        this.dismiss_picker(window, cx);
                        cx.stop_propagation();
                    }
                },
            ))
            // Escape cierra el selector aunque el foco se haya quedado en otro panel.
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.picker.is_some() && event.keystroke.key == "escape" {
                    this.dismiss_picker(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.open_file_picker(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenLanguageServers, window, cx| {
                match crate::lsp::ensure_user_config() {
                    Ok(path) => this.open_location(path, Default::default(), window, cx),
                    Err(error) => {
                        this.message = Some(error.to_string().into());
                        cx.notify();
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| {
                this.open_command_palette(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.sidebar_visible = !this.sidebar_visible;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &FocusTerminal, window, cx| {
                this.focus_terminal(window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusEditor, window, cx| {
                this.focus_editor(window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusExplorer, window, cx| {
                this.sidebar_visible = true;
                this.sidebar_view = SidebarView::Files;
                this.explorer_focus.focus(window, cx);
                if this.active_agent().is_some_and(|agent| agent.tree_selected.is_none()) {
                    this.move_in_tree(0, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| {
                // Llega aquí cuando el foco no está en las terminales.
                this.new_terminal_in(None, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitTerminal, window, cx| {
                this.split_terminal(window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitEditor, window, cx| {
                if let Some(group) = this.active_agent().map(|agent| agent.active_group) {
                    this.split_editor(group, None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ShowSourceControl, window, cx| {
                this.sidebar_visible = true;
                this.sidebar_view = SidebarView::SourceControl;
                this.commit_input.update(cx, |input, cx| input.focus(window, cx));
                this.refresh(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTerminalPanel, window, cx| {
                if this.terminal_visible {
                    this.terminal_visible = false;
                    // Sin archivos abiertos, el foco no se queda en la terminal oculta.
                    match this.active_agent().is_some_and(|agent| agent.active_file().is_some()) {
                        true => this.focus_editor(window, cx),
                        false => this.focus.focus(window, cx),
                    }
                } else {
                    this.focus_terminal(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTerminalPosition, _, cx| {
                this.terminal_bottom = !this.terminal_bottom;
                this.terminal_visible = true;
                crate::layout::set_terminal_bottom(this.terminal_bottom);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewExternalTerminal, _, cx| {
                this.open_external_terminal(cx)
            }))
            .on_action(cx.listener(|this, _: &NewAgent, window, cx| {
                this.start_new_agent(window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseAgent, window, cx| {
                this.close_agent(this.active, window, cx)
            }))
            // Pestañas de archivos (cuando el foco está en el editor).
            .on_action(cx.listener(|this, _: &CloseEditor, window, cx| {
                if let Some((group, index)) = this.active_tab_position() {
                    this.close_editor(group, index, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseOtherEditors, window, cx| {
                if let Some((group, index)) = this.active_tab_position() {
                    this.close_editors(group, CloseTabs::Others(index), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseEditorsToRight, window, cx| {
                if let Some((group, index)) = this.active_tab_position() {
                    this.close_editors(group, CloseTabs::RightOf(index), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseSavedEditors, window, cx| {
                if let Some((group, _)) = this.active_tab_position() {
                    this.close_editors(group, CloseTabs::Saved, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &CloseAllEditors, window, cx| {
                if let Some((group, _)) = this.active_tab_position() {
                    this.close_editors(group, CloseTabs::All, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &FocusNextGroup, window, cx| {
                this.cycle_group(1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousGroup, window, cx| {
                this.cycle_group(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.cycle_editor(1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.cycle_editor(-1, window, cx)
            }))
            // Explorador.
            .on_action(cx.listener(|this, _: &ExplorerUp, _, cx| this.move_in_tree(-1, cx)))
            .on_action(cx.listener(|this, _: &ExplorerDown, _, cx| this.move_in_tree(1, cx)))
            .on_action(cx.listener(|this, _: &ExplorerCollapse, _, cx| {
                this.set_tree_expanded(false, cx)
            }))
            .on_action(cx.listener(|this, _: &ExplorerExpand, _, cx| {
                this.set_tree_expanded(true, cx)
            }))
            .on_action(cx.listener(|this, _: &ExplorerRename, window, cx| {
                this.rename_tree_selection(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ExplorerTrash, window, cx| {
                if let Some(path) = this.active_agent().and_then(|a| a.tree_selected.clone()) {
                    this.trash_entry(path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ExplorerOpen, window, cx| {
                this.open_tree_selection(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ExplorerCopy, _, cx| {
                if let Some(path) = this.active_agent().and_then(|a| a.tree_selected.clone()) {
                    this.copy_entries(vec![path], cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ExplorerPaste, _, cx| {
                let dir = this.selected_dir();
                this.paste_entries(dir, cx)
            }))
            .on_action(cx.listener(|this, _: &ImportFiles, window, cx| {
                let dir = this.selected_dir();
                this.prompt_import(dir, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyToDesktop, _, cx| {
                // Lo resaltado en el explorador o, si no hay nada, el archivo abierto.
                let agent = this.active_agent();
                let path = agent.and_then(|a| a.tree_selected.clone()).or_else(|| {
                    agent.and_then(|a| a.active_file()).map(|tab| tab.path(cx))
                });
                match (path, crate::fsops::desktop()) {
                    (Some(path), Some(desktop)) => this.export_entries(vec![path], desktop, cx),
                    _ => {
                        this.message = Some("Selecciona un archivo en el explorador".into());
                        cx.notify();
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &MarkdownPreview, window, cx| {
                this.toggle_preview(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MarkdownPreviewToSide, window, cx| {
                this.toggle_preview(true, window, cx)
            }));

        select_agent!(
            root,
            SelectAgent1 => 1, SelectAgent2 => 2, SelectAgent3 => 3, SelectAgent4 => 4,
            SelectAgent5 => 5, SelectAgent6 => 6, SelectAgent7 => 7, SelectAgent8 => 8,
            SelectAgent9 => 9
        )
        .child(div().flex_1().min_h_0().child({
            let sidebar = resizable_panel()
                .size(px(240.0))
                .size_range(px(150.0)..px(480.0))
                .visible(self.sidebar_visible)
                .child(self.render_sidebar(cx));
            let editors = self.render_editors(cx);
            // Sin archivos abiertos, las terminales ocupan todo el espacio junto a la barra
            // lateral; el editor vuelve en cuanto se abre algo.
            let no_tabs = self.active_agent().is_none_or(|agent| agent.tabs().next().is_none());
            if no_tabs && self.terminal_visible {
                h_resizable("columns-terminals-only")
                    .child(sidebar)
                    .child(resizable_panel().size_range(px(280.0)..Pixels::MAX).child(terminals))
            } else if self.terminal_bottom {
                // Como el panel de VSCode: editor arriba, terminales abajo.
                h_resizable("columns-bottom").child(sidebar).child(
                    resizable_panel().size_range(px(260.0)..Pixels::MAX).child(
                        v_resizable("main-rows")
                            .child(
                                resizable_panel()
                                    .size_range(px(120.0)..Pixels::MAX)
                                    .child(editors),
                            )
                            .child(
                                resizable_panel()
                                    .size(px(300.0))
                                    .size_range(px(100.0)..px(1200.0))
                                    .visible(self.terminal_visible)
                                    .child(terminals),
                            ),
                    ),
                )
            } else {
                h_resizable("columns")
                    .child(sidebar)
                    .child(resizable_panel().size_range(px(260.0)..Pixels::MAX).child(editors))
                    .child(
                        resizable_panel()
                            .size(px(560.0))
                            .size_range(px(280.0)..px(1600.0))
                            .visible(self.terminal_visible)
                            .child(terminals),
                    )
            }
        }))
        .child(self.render_status_bar(cx))
        .children(self.render_context_menu(cx))
        .children(picker)
    }
}

/// Acción lista para despachar desde un botón.
pub(crate) fn dispatch(action: impl Action) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
}
