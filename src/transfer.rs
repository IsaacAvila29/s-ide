//! Meter y sacar archivos del proyecto: arrastrar desde Finder o el Escritorio (se mueven),
//! arrastrar del explorador a Finder (se copian), mover dentro del explorador, ⌘C / ⌘V con
//! Finder, y los menús «Mover archivos aquí…», «Copiar al Escritorio» y «Exportar a…».

use std::{path::PathBuf, time::Duration};

use gpui::{
    ClipboardEntry, Context, ExternalDragPayload, FileDragPaths, PathPromptOptions, SharedString,
    Window, div, prelude::*, px,
};

use crate::{
    fsops::{self, Transfer},
    palette,
    workspace::Workspace,
};

/// Archivo o carpeta del explorador que se está arrastrando.
#[derive(Clone)]
pub(crate) struct DraggedEntry {
    pub root: PathBuf,
    /// Ruta relativa a `root`.
    pub path: String,
    pub is_dir: bool,
}

impl DraggedEntry {
    /// Lo que recibe Finder si el arrastre sale de la ventana: el archivo real.
    pub fn external_payload(&self) -> Option<ExternalDragPayload> {
        let absolute = self.root.join(&self.path);
        Some(ExternalDragPayload::Files(FileDragPaths::new([(absolute, self.is_dir)])))
    }
}

impl Render for DraggedEntry {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path).to_string();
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
            .child(name)
    }
}

/// Texto para los avisos: «nota.md» o «3 elementos».
fn describe(count: usize, first: &str) -> String {
    match count {
        1 => format!("«{first}»"),
        n => format!("{n} elementos"),
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Workspace {
    fn active_root(&self) -> Option<PathBuf> {
        self.active_agent().map(|agent| agent.worktree.path.clone())
    }

    /// Muestra un aviso (no un error) unos segundos.
    pub(crate) fn show_notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        self.message = None;
        self._notice_timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Trae al proyecto, en la carpeta `dir`, archivos de cualquier sitio. Mientras se
    /// copian (puede tardar con carpetas grandes) el explorador sigue funcionando.
    pub(crate) fn import_paths(
        &mut self,
        sources: Vec<PathBuf>,
        dir: String,
        transfer: Transfer,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.active_root() else { return };
        // Soltar en el explorador lo que se arrastró desde él mismo (salió de la ventana y
        // volvió) es moverlo dentro del proyecto.
        if let [source] = sources.as_slice()
            && let Ok(relative) = source.strip_prefix(&root)
            && transfer == Transfer::Move
        {
            let relative = relative.to_string_lossy().into_owned();
            self.move_entry(relative, dir, cx);
            return;
        }
        let first = sources.first().map(|source| file_name(source)).unwrap_or_default();
        let what = describe(sources.len(), &first);
        self.show_notice(
            match transfer {
                Transfer::Move => format!("Moviendo {what} al proyecto…"),
                Transfer::Copy => format!("Copiando {what} al proyecto…"),
            },
            cx,
        );
        let work_root = root.clone();
        let work_dir = dir.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { fsops::import(&work_root, &work_dir, &sources, transfer) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(created) => {
                        let verb = match transfer {
                            Transfer::Move => "Movido",
                            Transfer::Copy => "Copiado",
                        };
                        let place = if dir.is_empty() { "la raíz".to_string() } else { dir.clone() };
                        this.show_notice(format!("{verb} {what} a {place}"), cx);
                        this.reload_files(cx);
                        if let Some(agent) =
                            this.agents.iter_mut().find(|agent| agent.worktree.path == root)
                        {
                            if !dir.is_empty() {
                                agent.expanded.insert(dir.clone());
                                agent.expanded.extend(crate::explorer::ancestors(&dir));
                            }
                            agent.tree_selected = created.first().cloned();
                        }
                    }
                    Err(error) => {
                        this.notice = None;
                        this.message = Some(format!("{error:#}").into());
                        this.reload_files(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Arrastrar dentro del explorador: mueve `path` a la carpeta `dir`.
    pub(crate) fn move_entry(&mut self, path: String, dir: String, cx: &mut Context<Self>) {
        let Some(root) = self.active_root() else { return };
        if fsops::parent(&path) == dir {
            return;
        }
        match fsops::move_into(&root, &path, &dir) {
            Ok(moved) => {
                self.message = None;
                self.follow_move(&path, &moved, cx);
                if let Some(agent) = self.agents.get_mut(self.active)
                    && !dir.is_empty()
                {
                    agent.expanded.insert(dir.clone());
                }
                self.reload_files(cx);
            }
            Err(error) => self.message = Some(error.to_string().into()),
        }
        cx.notify();
    }

    /// Saca copias de archivos del proyecto a una carpeta de fuera.
    pub(crate) fn export_entries(
        &mut self,
        paths: Vec<String>,
        destination: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.active_root() else { return };
        let first = paths.first().map(|path| path.rsplit('/').next().unwrap_or(path).to_string());
        let what = describe(paths.len(), &first.unwrap_or_default());
        let place = match fsops::desktop().is_some_and(|desktop| desktop == destination) {
            true => "el Escritorio".to_string(),
            false => destination.display().to_string(),
        };
        self.show_notice(format!("Copiando {what} a {place}…"), cx);
        cx.spawn(async move |this, cx| {
            let work_destination = destination.clone();
            let result = cx
                .background_executor()
                .spawn(async move { fsops::export(&root, &paths, &work_destination) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(created) => {
                        let names: Vec<String> = created.iter().map(|path| file_name(path)).collect();
                        let what = describe(names.len(), names.first().map_or("", String::as_str));
                        this.show_notice(format!("Copiado {what} a {place}"), cx);
                    }
                    Err(error) => {
                        this.notice = None;
                        this.message = Some(format!("{error:#}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// «Mover archivos aquí…»: elige archivos o carpetas de cualquier sitio y los trae.
    pub(crate) fn prompt_import(&mut self, dir: String, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some("Mover al proyecto".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            this.update(cx, |this, cx| this.import_paths(paths, dir, Transfer::Move, cx)).ok();
        })
        .detach();
    }

    /// «Exportar a…»: elige una carpeta y deja allí una copia.
    pub(crate) fn prompt_export(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let folders = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Exportar aquí".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(folders))) = folders.await else { return };
            let Some(folder) = folders.into_iter().next() else { return };
            this.update(cx, |this, cx| this.export_entries(paths, folder, cx)).ok();
        })
        .detach();
    }

    /// ⌘C en el explorador: deja el archivo en el portapapeles para pegarlo en Finder.
    pub(crate) fn copy_entries(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let Some(root) = self.active_root() else { return };
        let absolute: Vec<PathBuf> = paths.iter().map(|path| root.join(path)).collect();
        if write_files_to_pasteboard(&absolute) {
            let first = paths.first().map(|path| path.rsplit('/').next().unwrap_or(path).to_string());
            let what = describe(paths.len(), &first.unwrap_or_default());
            self.show_notice(format!("{what} en el portapapeles: ⌘V lo pega en Finder o aquí"), cx);
        } else {
            self.message = Some("No se pudo copiar al portapapeles".into());
            cx.notify();
        }
    }

    /// ⌘V en el explorador: pega en `dir` (copia) los archivos copiados en Finder o aquí.
    pub(crate) fn paste_entries(&mut self, dir: String, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = cx
            .read_from_clipboard()
            .into_iter()
            .flat_map(|item| item.entries)
            .filter_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
                _ => None,
            })
            .flatten()
            .collect();
        if paths.is_empty() {
            self.message = Some("No hay archivos en el portapapeles (⌘C en Finder los copia)".into());
            cx.notify();
            return;
        }
        self.import_paths(paths, dir, Transfer::Copy, cx);
    }

    /// Carpeta donde se pega o se suelta según lo resaltado en el explorador.
    pub(crate) fn selected_dir(&self) -> String {
        let Some(agent) = self.active_agent() else { return String::new() };
        let Some(selected) = agent.tree_selected.as_deref() else { return String::new() };
        match agent.files.iter().any(|file| file == selected) {
            true => fsops::parent(selected).to_string(),
            false => selected.to_string(),
        }
    }
}

/// Pone archivos en el portapapeles de macOS como lo hace Finder (URLs de archivo), para
/// que ⌘V en Finder los pegue. GPUI solo sabe leerlos, no escribirlos.
#[cfg(target_os = "macos")]
fn write_files_to_pasteboard(paths: &[PathBuf]) -> bool {
    use objc2::{rc::Retained, runtime::ProtocolObject};
    use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSString, NSURL};

    if paths.is_empty() {
        return false;
    }
    let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
        .iter()
        .map(|path| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            ProtocolObject::from_retained(url)
        })
        .collect();
    let array = NSArray::from_retained_slice(&urls);
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    pasteboard.writeObjects(&array)
}

#[cfg(not(target_os = "macos"))]
fn write_files_to_pasteboard(_: &[PathBuf]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_one_or_several_entries() {
        assert_eq!(describe(1, "nota.md"), "«nota.md»");
        assert_eq!(describe(3, "nota.md"), "3 elementos");
    }
}
