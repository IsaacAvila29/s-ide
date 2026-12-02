//! Editor de un archivo: abrir, editar, guardar, buscar y las operaciones de línea.

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use anyhow::{Context as _, bail};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription,
    Task, Window, div, prelude::*, px,
};
use gpui_kit::component::input::{
    CompletionProvider, DefinitionProvider, Editor, EditorState, Escape, HoverProvider, Input, InputEditsEvent, InputEvent, InputState, Position,
    ShowDocumentHandler,
};

use gpui_kit::component::highlighter::{Diagnostic, DiagnosticSeverity};

use crate::{
    claude,
    ghost::GhostProvider,
    editor_ops::{self, Edit},
    inline_chat,
    lsp::{self, CodeCompletion, Navigation, PendingCursor},
    keymap::{
        FormatDocument,
        DeleteLine, DuplicateLineDown, DuplicateLineUp, FindNext, FindPrevious, GoToLine,
        InlineChat, MoveLineDown, MoveLineUp, Save, SelectNextOccurrence, ToggleComment,
    },
    palette,
};

/// Líneas de la propuesta de Claude que se muestran antes de aplicar.
const PREVIEW_LINES: usize = 400;

enum ChatStatus {
    /// Esperando a que el usuario escriba la instrucción.
    Asking,
    Running,
    /// Hay propuesta: Enter la aplica.
    Ready,
    Failed(SharedString),
}

/// Chat en línea abierto sobre este archivo.
struct Chat {
    input: Entity<InputState>,
    /// Región que se va a reemplazar y el texto que tenía al preguntar.
    range: Range<usize>,
    original: String,
    status: ChatStatus,
    proposal: String,
    /// Petición en curso; soltarla la cancela.
    request: Option<Task<()>>,
    _input_events: Subscription,
}

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Pausa al teclear antes de mandar el texto al servidor (para sus diagnósticos).
const LSP_SYNC_DELAY: Duration = Duration::from_millis(300);

pub enum EditorEvent {
    DirtyChanged,
    /// El usuario pidió "ir a línea"; el espacio de trabajo muestra el campo.
    GoToLineRequested,
    /// "Ir a la definición" llevó a otro archivo: el espacio de trabajo lo abre ahí.
    OpenLocation { path: PathBuf, position: Position },
    /// Cambiaron los errores o avisos del archivo (la barra de estado los cuenta).
    DiagnosticsChanged,
    Failed(String),
}

pub struct EditorPane {
    path: PathBuf,
    /// Ruta relativa al worktree, para mostrar.
    relative: String,
    state: Entity<EditorState>,
    dirty: bool,
    /// Fecha de modificación del archivo cuando se leyó o guardó por última vez.
    modified: Option<SystemTime>,
    chat: Option<Chat>,
    /// El archivo abierto en su servidor de lenguaje, si lo tiene.
    lsp: Option<Rc<lsp::Document>>,
    /// Dónde dejar el cursor al aceptar una sugerencia que no lo deja al final.
    pending_cursor: PendingCursor,
    /// Errores y avisos que publicó el servidor.
    diagnostic_counts: (usize, usize),
    _lsp_sync: Task<()>,
    _diagnostics: Task<()>,
    /// Formato en curso; soltarlo lo cancela.
    _format: Task<()>,
    _changes: Subscription,
    _edits: Subscription,
}

impl EventEmitter<EditorEvent> for EditorPane {}

impl Focusable for EditorPane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

/// Nombre de lenguaje para el resaltado, a partir de la ruta.
fn language_for(path: &std::path::Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_lowercase();
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match (name.as_str(), extension.as_str()) {
        ("makefile", _) => "make".into(),
        ("dockerfile", _) => "bash".into(),
        ("cargo.lock", _) => "toml".into(),
        (_, "mts" | "cts") => "typescript".into(),
        (_, "gql") => "graphql".into(),
        // Sin gramática propia de Vue: su plantilla se parece lo bastante a HTML.
        (_, "vue") => "html".into(),
        (_, "jsx" | "mjs" | "cjs") => "javascript".into(),
        (_, "h") => "c".into(),
        (_, "hpp" | "cc" | "hh") => "cpp".into(),
        (_, "htm") => "html".into(),
        (_, "zsh") => "bash".into(),
        (_, "") => "text".into(),
        (_, other) => other.to_string(),
    }
}

impl EditorPane {
    pub fn open(
        path: PathBuf,
        relative: String,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<Entity<Self>> {
        let metadata =
            std::fs::metadata(&path).with_context(|| format!("no existe {relative}"))?;
        let modified = metadata.modified().ok();
        if metadata.len() > MAX_FILE_BYTES {
            bail!("{relative} es demasiado grande para el editor");
        }
        let bytes = std::fs::read(&path)?;
        let Ok(text) = String::from_utf8(bytes) else {
            bail!("{relative} no es un archivo de texto");
        };
        let language = language_for(&path);

        Ok(cx.new(|cx| {
            let state = cx.new(|cx| {
                // Sin ajuste de línea: el código conserva su formato y se desplaza en horizontal.
                EditorState::new(window, cx)
                    .language(language)
                    .soft_wrap(false)
                    .default_value(text.clone())
            });
            let changes = cx.subscribe(&state, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.set_dirty(true, cx);
                    this.schedule_lsp_sync(cx);
                }
            });
            let edits = cx.subscribe(&state, |this: &mut Self, _, event: &InputEditsEvent, cx| {
                this.place_pending_cursor(event, cx)
            });
            let mut this = Self {
                path,
                relative,
                state,
                dirty: false,
                modified,
                chat: None,
                lsp: None,
                pending_cursor: PendingCursor::default(),
                diagnostic_counts: (0, 0),
                _lsp_sync: Task::ready(()),
                _diagnostics: Task::ready(()),
                _format: Task::ready(()),
                _changes: changes,
                _edits: edits,
            };
            this.attach_providers(&text, cx);
            this
        }))
    }

    /// Carpeta del proyecto: la ruta sin la parte relativa. `None` si el archivo está
    /// fuera de él (se abrió con su ruta absoluta, como una dependencia).
    fn worktree_root(&self) -> Option<PathBuf> {
        let relative = Path::new(&self.relative);
        if relative.is_absolute() {
            return None;
        }
        self.path.ancestors().nth(relative.components().count()).map(Path::to_path_buf)
    }

    /// Conecta el editor con quien sugiere y navega: el servidor de lenguaje del archivo
    /// (menú de autocompletado, Cmd+clic, ayuda al pasar el ratón) y Claude (sugerencias
    /// fantasma, Tab acepta).
    fn attach_providers(&mut self, text: &str, cx: &mut Context<Self>) {
        // El documento anterior se suelta antes, para que el servidor lo cierre.
        self.lsp = None;
        let doc = lsp::Document::open(&self.path, self.worktree_root().as_deref(), text).map(Rc::new);
        let ghost = GhostProvider {
            path: self.relative.clone(),
            cwd: self.path.parent().unwrap_or(&self.path).to_path_buf(),
        };
        let completion: Rc<dyn CompletionProvider> = Rc::new(CodeCompletion {
            doc: doc.clone(),
            ghost,
            pending: self.pending_cursor.clone(),
        });
        let navigation = doc.clone().map(|doc| Rc::new(Navigation { doc }));
        let definition = navigation.clone().map(|nav| nav as Rc<dyn DefinitionProvider>);
        let hover = navigation.map(|nav| nav as Rc<dyn HoverProvider>);
        let show_document = doc.is_some().then(|| self.show_document_handler(cx));

        self.state.update(cx, |state, _| {
            let lsp = state.lsp_mut();
            lsp.completion_provider = Some(completion);
            lsp.definition_provider = definition;
            lsp.hover_provider = hover;
            lsp.show_document = show_document;
        });
        self._diagnostics = match &doc {
            Some(doc) => self.listen_diagnostics(doc.diagnostics(), cx),
            None => Task::ready(()),
        };
        self.lsp = doc;
    }

    /// Mientras se escribe, el servidor recibe el texto tras una pausa breve: así sus
    /// diagnósticos siguen al día sin mandarle el archivo en cada tecla.
    fn schedule_lsp_sync(&mut self, cx: &mut Context<Self>) {
        if self.lsp.is_none() {
            return;
        }
        self._lsp_sync = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LSP_SYNC_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(doc) = &this.lsp {
                    doc.sync(&this.state.read(cx).value());
                }
            });
        });
    }

    /// Recibe los diagnósticos de cada servidor y los pinta (subrayado y mensaje al pasar
    /// el ratón). Cada servidor reemplaza los suyos; se muestran los de todos juntos.
    fn listen_diagnostics(
        &self,
        published: async_channel::Receiver<(String, serde_json::Value)>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut by_server: HashMap<String, Vec<lsp_types::Diagnostic>> = HashMap::new();
            while let Ok((server, list)) = published.recv().await {
                by_server.insert(server, serde_json::from_value(list).unwrap_or_default());
                if this.update(cx, |this, cx| this.show_diagnostics(&by_server, cx)).is_err() {
                    break;
                }
            }
        })
    }

    fn show_diagnostics(
        &mut self,
        by_server: &HashMap<String, Vec<lsp_types::Diagnostic>>,
        cx: &mut Context<Self>,
    ) {
        let text = self.state.read(cx).value().to_string();
        let mut counts = (0, 0);
        let diagnostics: Vec<Diagnostic> = by_server
            .values()
            .flatten()
            .map(|published| {
                let range = lsp::range_to_editor(&text, published.range);
                let mut diagnostic = Diagnostic::new(range.start..range.end, published.message.clone());
                if let Some(severity) = published.severity {
                    diagnostic = diagnostic.with_severity(severity);
                }
                if let Some(source) = &published.source {
                    diagnostic = diagnostic.with_source(source.clone());
                }
                match diagnostic.severity {
                    DiagnosticSeverity::Error => counts.0 += 1,
                    DiagnosticSeverity::Warning => counts.1 += 1,
                    _ => {}
                }
                diagnostic
            })
            .collect();
        self.state.update(cx, |state, cx| {
            let text = state.text().clone();
            if let Some(set) = state.diagnostics_mut() {
                set.reset(&text);
                set.extend(diagnostics);
            }
            cx.notify();
        });
        if counts != self.diagnostic_counts {
            self.diagnostic_counts = counts;
            cx.emit(EditorEvent::DiagnosticsChanged);
        }
    }

    /// Errores y avisos del archivo.
    pub fn diagnostic_counts(&self) -> (usize, usize) {
        self.diagnostic_counts
    }

    /// Una sugerencia aceptada que traía un hueco (`foo($1)`) deja el cursor en él: se
    /// reconoce al ver pasar su texto exacto como una inserción.
    fn place_pending_cursor(&mut self, event: &InputEditsEvent, cx: &mut Context<Self>) {
        if self.pending_cursor.borrow().is_empty() {
            return;
        }
        for (edit, rope) in event.edits() {
            if edit.new_end_byte <= edit.start_byte + 1 || edit.new_end_byte > rope.len() {
                continue;
            }
            let inserted = rope.slice(edit.start_byte..edit.new_end_byte).to_string();
            let selection = self
                .pending_cursor
                .borrow()
                .iter()
                .find(|(text, _)| *text == inserted)
                .map(|(_, selection)| selection.clone());
            if let Some(selection) = selection {
                self.pending_cursor.borrow_mut().clear();
                let start = edit.start_byte;
                self.state.update(cx, |state, cx| {
                    state.set_selected_range(start + selection.start..start + selection.end, cx)
                });
                return;
            }
        }
    }

    /// Una definición en este mismo archivo la resuelve el editor moviendo el cursor; una
    /// en otro archivo se pasa al espacio de trabajo para abrirlo.
    fn show_document_handler(&self, cx: &mut Context<Self>) -> ShowDocumentHandler {
        let pane = cx.entity().downgrade();
        let own = self.path.clone();
        Rc::new(move |params, window, cx| {
            let Some(path) = lsp::uri_to_path(params.uri.as_str()) else { return false };
            if path == own {
                return false;
            }
            let position = params.selection.map(|range| range.start).unwrap_or_default();
            let pane = pane.clone();
            window.defer(cx, move |_, cx| {
                let _ = pane.update(cx, |_, cx| {
                    cx.emit(EditorEvent::OpenLocation { path, position })
                });
            });
            true
        })
    }

    /// El archivo se renombró o movió: el editor sigue apuntando a él.
    pub fn retarget(&mut self, path: PathBuf, relative: String, cx: &mut Context<Self>) {
        self.path = path;
        self.relative = relative;
        let text = self.state.read(cx).value().to_string();
        self.attach_providers(&text, cx);
        cx.notify();
    }

    /// Lleva el cursor a una posición (línea y columna en caracteres, desde 0).
    pub fn go_to_position(&mut self, position: Position, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.set_cursor_position(position, window, cx));
    }

    pub fn relative_path(&self) -> &str {
        &self.relative
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn set_dirty(&mut self, dirty: bool, cx: &mut Context<Self>) {
        if self.dirty != dirty {
            self.dirty = dirty;
            cx.emit(EditorEvent::DirtyChanged);
            cx.notify();
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let text = self.state.read(cx).value();
        match std::fs::write(&self.path, text.as_bytes()) {
            Ok(()) => {
                self.modified = self.disk_modified();
                if let Some(doc) = &self.lsp {
                    doc.saved(&text);
                }
                self.set_dirty(false, cx);
            }
            Err(error) => cx.emit(EditorEvent::Failed(format!(
                "No se pudo guardar {}: {error}",
                self.relative
            ))),
        }
    }

    /// Guardar desde el atajo o el menú: con el formato al guardar activado, primero da
    /// formato (si el archivo tiene formateador) y guarda al terminar.
    pub fn save_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::format::on_save() {
            self.format(true, window, cx);
        } else {
            self.save(cx);
        }
    }

    /// Da formato al archivo con su formateador externo (Prettier, Ruff...) o, si no tiene,
    /// con el de su servidor de lenguaje. Con `then_save`, guarda después aunque falle.
    pub fn format(&mut self, then_save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.state.read(cx).value().to_string();
        let formatted: Task<anyhow::Result<String>> =
            if let Some(external) = crate::format::external_for(&self.path, self.worktree_root().as_deref()) {
                let input = text.clone();
                cx.background_executor().spawn(async move { external.run(&input) })
            } else if let Some(request) = self.lsp.as_ref().and_then(|doc| doc.format(&text)) {
                let input = text.clone();
                cx.background_executor().spawn(async move {
                    let edits: Option<Vec<lsp_types::TextEdit>> =
                        serde_json::from_value(request.await?)?;
                    Ok(crate::format::apply_edits(&input, edits.unwrap_or_default()))
                })
            } else {
                if then_save {
                    self.save(cx);
                } else {
                    cx.emit(EditorEvent::Failed(format!(
                        "No hay formateador para {}: configúralo en \"Configurar servidores de lenguaje\"",
                        self.relative
                    )));
                }
                return;
            };

        self._format = cx.spawn_in(window, async move |this, cx| {
            let result = formatted.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    // Si se siguió escribiendo mientras tanto, el resultado ya no vale.
                    Ok(new_text) if this.state.read(cx).value().as_ref() == text => {
                        if new_text != text {
                            this.replace_keeping_cursor(&text, new_text, window, cx);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => cx.emit(EditorEvent::Failed(error.to_string())),
                }
                if then_save {
                    this.save(cx);
                }
            });
        });
    }

    /// Reemplaza todo el texto (un solo paso de deshacer) y deja el cursor en la misma
    /// línea y columna, o lo más cerca posible.
    fn replace_keeping_cursor(
        &mut self,
        old_text: &str,
        new_text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.state.read(cx).cursor().min(old_text.len());
        let before = &old_text[..old_text.floor_char_boundary(cursor)];
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().unwrap_or("").chars().count();
        let line = line.min(new_text.lines().count().saturating_sub(1));
        self.state.update(cx, |state, cx| {
            state.replace_all(new_text, window, cx);
            state.set_cursor_position(Position::new(line as u32, column as u32), window, cx);
        });
        self.set_dirty(true, cx);
    }

    fn disk_modified(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.path).and_then(|metadata| metadata.modified()).ok()
    }

    /// Si el archivo cambió en disco (lo editó un agente) y aquí no hay cambios sin
    /// guardar, vuelve a cargarlo conservando la posición del cursor.
    pub fn reload_if_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_disk = self.disk_modified();
        if self.dirty || on_disk.is_none() || on_disk == self.modified {
            return;
        }
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        self.modified = on_disk;
        if text == self.state.read(cx).value().as_ref() {
            return;
        }
        let cursor = self.state.read(cx).cursor().min(text.len());
        let cursor = (0..=cursor).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        self.state.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.set_selected_range(cursor..cursor, cx);
        });
        cx.notify();
    }

    /// Lleva el cursor a una línea (la primera es la 1).
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let position = Position { line: line.saturating_sub(1) as u32, character: 0 };
        self.state.update(cx, |state, cx| state.set_cursor_position(position, window, cx));
    }

    fn selection(&self, cx: &App) -> Range<usize> {
        let range = self.state.read(cx).selected_range();
        range.start.min(range.end)..range.start.max(range.end)
    }

    /// Aplica una operación de línea como un solo paso de deshacer.
    fn edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        operation: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
    ) {
        let text = self.state.read(cx).value();
        let Some(edit) = operation(&text, self.selection(cx)) else { return };
        self.state.update(cx, |state, cx| {
            state.replace_all(edit.text, window, cx);
            state.set_selected_range(edit.selection, cx);
        });
        self.set_dirty(true, cx);
    }

    fn toggle_comment(&mut self, _: &ToggleComment, window: &mut Window, cx: &mut Context<Self>) {
        let key = match self.path.extension().and_then(|e| e.to_str()) {
            Some(extension) => extension.to_string(),
            None => self.path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string(),
        };
        if let Some(prefix) = editor_ops::comment_prefix(&key) {
            self.edit(window, cx, |text, selection| {
                editor_ops::toggle_comment(text, selection, prefix)
            });
        }
    }

    fn select_next(&mut self, _: &SelectNextOccurrence, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.state.read(cx).value();
        let selection = self.selection(cx);
        if selection.is_empty() {
            if let Some(word) = editor_ops::word_at(&text, selection.start) {
                self.state.update(cx, |state, cx| state.set_selected_range(word, cx));
            }
        } else if let Some(next) = editor_ops::next_occurrence(&text, &selection) {
            self.state.update(cx, |state, cx| state.add_selection(next, cx));
        }
    }
}

// Chat en línea con Claude Code (Cmd+I).
impl EditorPane {
    fn start_chat(&mut self, _: &InlineChat, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection(cx);
        let original = self.state.read(cx).value()[range.clone()].to_string();
        let placeholder = if original.is_empty() {
            "Pide a Claude código para insertar en el cursor…"
        } else {
            "Pide a Claude un cambio sobre la selección…"
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.chat_enter(window, cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.chat = Some(Chat {
            input,
            range,
            original,
            status: ChatStatus::Asking,
            proposal: String::new(),
            request: None,
            _input_events: events,
        });
        cx.notify();
    }

    /// Enter en el campo: envía la instrucción, o aplica la propuesta si ya la hay.
    fn chat_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.chat.as_ref().map(|chat| &chat.status) {
            Some(ChatStatus::Asking | ChatStatus::Failed(_)) => self.send_chat(cx),
            Some(ChatStatus::Ready) => self.accept_chat(window, cx),
            Some(ChatStatus::Running) | None => {}
        }
    }

    fn send_chat(&mut self, cx: &mut Context<Self>) {
        let text = self.state.read(cx).value();
        let Some(chat) = self.chat.as_mut() else { return };
        let instruction = chat.input.read(cx).value();
        if instruction.trim().is_empty() {
            return;
        }
        // La región se fijó al abrir el chat; si el archivo cambió desde entonces, no vale.
        if text.get(chat.range.clone()) != Some(chat.original.as_str()) {
            chat.status =
                ChatStatus::Failed("El archivo cambió: cierra el chat y vuelve a abrirlo".into());
            cx.notify();
            return;
        }
        let prompt = inline_chat::build_prompt(&self.relative, &text, &chat.range, &instruction);
        let cwd = self.path.parent().unwrap_or(&self.path).to_path_buf();
        let request = match claude::ask(&cwd, inline_chat::SYSTEM_PROMPT, prompt, &inline_chat::model()) {
            Ok(request) => request,
            Err(error) => {
                chat.status = ChatStatus::Failed(error.to_string().into());
                cx.notify();
                return;
            }
        };

        chat.status = ChatStatus::Running;
        chat.proposal.clear();
        chat.request = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = request.events.recv().await {
                let alive = this.update(cx, |this, cx| {
                    let Some(chat) = this.chat.as_mut() else { return };
                    match event {
                        claude::Event::Delta(text) => chat.proposal.push_str(&text),
                        claude::Event::Finished(Ok(reply)) => {
                            chat.proposal = inline_chat::clean_reply(&reply);
                            chat.status = ChatStatus::Ready;
                        }
                        claude::Event::Finished(Err(error)) => {
                            chat.status = ChatStatus::Failed(error.into());
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// Reemplaza la región por la propuesta, como un solo paso de deshacer.
    fn accept_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.as_mut() else { return };
        let text = self.state.read(cx).value();
        if text.get(chat.range.clone()) != Some(chat.original.as_str()) {
            chat.status = ChatStatus::Failed(
                "El archivo cambió mientras Claude respondía: no se aplicó nada".into(),
            );
            cx.notify();
            return;
        }
        let range = chat.range.clone();
        let proposal = std::mem::take(&mut chat.proposal);
        let new_text = format!("{}{}{}", &text[..range.start], proposal, &text[range.end..]);
        self.state.update(cx, |state, cx| {
            state.replace_all(new_text, window, cx);
            state.set_selected_range(range.start..range.start + proposal.len(), cx);
        });
        self.set_dirty(true, cx);
        self.close_chat(window, cx);
    }

    /// Cierra el chat; si había una petición en curso, se cancela.
    fn close_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.take().is_some() {
            self.state.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    fn render_chat(&self, chat: &Chat, cx: &mut Context<Self>) -> impl IntoElement {
        let (hint, hint_color) = match &chat.status {
            ChatStatus::Asking => ("Enter envía · Esc cierra".into(), palette::text_muted()),
            ChatStatus::Running => ("Claude está escribiendo… · Esc cancela".into(), palette::accent()),
            ChatStatus::Ready => ("Enter aplica · Esc descarta".into(), palette::added()),
            ChatStatus::Failed(error) => (error.clone(), palette::removed()),
        };
        let total = chat.proposal.lines().count();
        let lines: Vec<SharedString> = chat
            .proposal
            .lines()
            .take(PREVIEW_LINES)
            // Una línea vacía no ocuparía alto: se pinta un espacio.
            .map(|line| if line.is_empty() { " ".into() } else { line.to_string().into() })
            .collect();

        div()
            .key_context("InlineChat")
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                this.close_chat(window, cx);
                cx.stop_propagation();
            }))
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .p_2()
            .bg(palette::panel_bg())
            .border_b_1()
            .border_color(palette::accent())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_none().text_color(palette::accent()).child("✦"))
                    .child(div().flex_1().min_w_0().child(Input::new(&chat.input)))
                    .child(
                        div()
                            .id("chat-close")
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded_sm()
                            .text_color(palette::text_muted())
                            .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                            .on_click(cx.listener(|this, _, window, cx| this.close_chat(window, cx)))
                            .child("×"),
                    ),
            )
            .when(!lines.is_empty(), |el| {
                el.child(
                    div()
                        .id("chat-proposal")
                        .max_h(px(280.0))
                        .overflow_y_scroll()
                        .p_2()
                        .rounded_sm()
                        .bg(palette::editor_bg())
                        .font_family(palette::mono_font())
                        .text_xs()
                        .children(lines.into_iter().map(|line| div().flex_none().child(line)))
                        .when(total > PREVIEW_LINES, |el| {
                            el.child(
                                div()
                                    .text_color(palette::text_muted())
                                    .child(format!("… y {} líneas más", total - PREVIEW_LINES)),
                            )
                        }),
                )
            })
            .child(div().text_xs().text_color(hint_color).child(hint))
    }
}

impl Render for EditorPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("EditorPane")
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save_requested(window, cx)))
            .on_action(cx.listener(|this, _: &FormatDocument, window, cx| {
                this.format(false, window, cx)
            }))
            .on_action(cx.listener(|_, _: &GoToLine, _, cx| {
                cx.emit(EditorEvent::GoToLineRequested)
            }))
            .on_action(cx.listener(Self::start_chat))
            .on_action(cx.listener(Self::toggle_comment))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(|this, _: &MoveLineUp, window, cx| {
                this.edit(window, cx, |text, selection| editor_ops::move_lines(text, selection, true))
            }))
            .on_action(cx.listener(|this, _: &MoveLineDown, window, cx| {
                this.edit(window, cx, |text, selection| editor_ops::move_lines(text, selection, false))
            }))
            .on_action(cx.listener(|this, _: &DuplicateLineUp, window, cx| {
                this.edit(window, cx, |text, selection| {
                    editor_ops::duplicate_lines(text, selection, false)
                })
            }))
            .on_action(cx.listener(|this, _: &DuplicateLineDown, window, cx| {
                this.edit(window, cx, |text, selection| {
                    editor_ops::duplicate_lines(text, selection, true)
                })
            }))
            .on_action(cx.listener(|this, _: &DeleteLine, window, cx| {
                this.edit(window, cx, editor_ops::delete_lines)
            }))
            .on_action(cx.listener(|this, _: &FindNext, _, cx| {
                this.state.update(cx, |state, cx| {
                    state.next_search_match(cx);
                })
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, _, cx| {
                this.state.update(cx, |state, cx| {
                    state.previous_search_match(cx);
                })
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::editor_bg())
            .children(self.chat.as_ref().map(|chat| self.render_chat(chat, cx).into_any_element()))
            .child(
                div().flex_1().min_h_0().child(
                    Editor::new(&self.state).appearance(false).bordered(false).size_full(),
                ),
            )
    }
}
