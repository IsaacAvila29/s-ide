//! Vista previa de Markdown en una pestaña, como la de VSCode (⇧⌘V, ⌘K V): títulos, listas,
//! tablas, código resaltado, enlaces e imágenes del proyecto. Sigue al texto del editor
//! mientras se escribe, y al disco si el archivo no está abierto.

use std::{
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, ImageSource, SharedString, Task, Window,
    div, prelude::*, px,
};
use gpui_kit::component::text::{FrontmatterPlugin, MarkdownExtensions, TextView};

use crate::palette;

/// Archivos que se pueden ver como Markdown.
pub fn is_markdown(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".md", ".markdown", ".mdown", ".mkd", ".mdx"].iter().any(|ext| lower.ends_with(ext))
}

pub enum MarkdownEvent {
    /// Abrir el texto del archivo en un editor.
    OpenSource(String),
    /// Un enlace a otro archivo del proyecto (ruta relativa).
    OpenLink(String),
}

pub struct MarkdownView {
    root: PathBuf,
    path: String,
    text: SharedString,
    /// Fecha del archivo leído, para recargarlo si otro (un agente) lo cambia.
    modified: Option<SystemTime>,
    error: Option<SharedString>,
    /// Los enlaces se pulsan dentro del TextView, que no puede tocar la vista: los manda
    /// por este canal.
    links: async_channel::Sender<SharedString>,
    focus: FocusHandle,
    _links: Task<()>,
}

impl EventEmitter<MarkdownEvent> for MarkdownView {}

impl Focusable for MarkdownView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MarkdownView {
    /// `text` es el del editor si el archivo está abierto; si no, se lee del disco.
    pub fn new(root: PathBuf, path: String, text: Option<SharedString>, cx: &mut Context<Self>) -> Self {
        let (sender, receiver) = async_channel::unbounded::<SharedString>();
        let links = cx.spawn(async move |this, cx| {
            while let Ok(url) = receiver.recv().await {
                let handled = this.update(cx, |this, cx| this.follow(&url, cx));
                if handled.is_err() {
                    break;
                }
            }
        });
        let mut this = Self {
            root,
            path,
            text: SharedString::default(),
            modified: None,
            error: None,
            links: sender,
            focus: cx.focus_handle(),
            _links: links,
        };
        match text {
            Some(text) => this.set_text(text, cx),
            None => this.reload_from_disk(cx),
        }
        this
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// Identifica la pestaña: no se confunde con el editor del mismo archivo.
    pub fn key(&self) -> String {
        key(&self.path)
    }

    pub fn title(&self) -> String {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        format!("Vista previa {name}")
    }

    /// Texto nuevo desde el editor abierto.
    pub fn set_text(&mut self, text: SharedString, cx: &mut Context<Self>) {
        if text != self.text || self.error.is_some() {
            self.text = text;
            self.error = None;
            cx.notify();
        }
    }

    /// Relee el archivo si cambió en disco desde la última lectura.
    pub fn reload_from_disk(&mut self, cx: &mut Context<Self>) {
        let absolute = self.root.join(&self.path);
        let modified = std::fs::metadata(&absolute).and_then(|m| m.modified()).ok();
        if modified.is_some() && modified == self.modified && self.error.is_none() {
            return;
        }
        self.modified = modified;
        match std::fs::read_to_string(&absolute) {
            Ok(text) => self.set_text(text.into(), cx),
            Err(error) => {
                self.error = Some(format!("No se pudo leer {}: {error}", self.path).into());
                cx.notify();
            }
        }
    }

    pub fn retarget(&mut self, path: String, cx: &mut Context<Self>) {
        self.path = path;
        cx.notify();
    }

    fn follow(&mut self, url: &str, cx: &mut Context<Self>) {
        match resolve_link(&self.path, url) {
            Link::Web(url) => cx.open_url(&url),
            Link::Project(path) => {
                if self.root.join(&path).exists() {
                    cx.emit(MarkdownEvent::OpenLink(path));
                }
            }
            Link::Nowhere => {}
        }
    }
}

pub fn key(path: &str) -> String {
    format!("preview:{path}")
}

impl Render for MarkdownView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.path.clone();
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap_2()
            .h(px(26.0))
            .px_3()
            .text_xs()
            .text_color(palette::text_muted())
            .child(
                div()
                    .id("markdown-open-source")
                    .px_2()
                    .rounded_sm()
                    .hover(|el| el.bg(palette::selected_bg()).text_color(palette::text()))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(MarkdownEvent::OpenSource(path.clone()))
                    }))
                    .child("Editar el texto  ⇧⌘V"),
            );

        let body = match &self.error {
            Some(error) => div()
                .flex_1()
                .p_4()
                .text_color(palette::removed())
                .child(error.clone())
                .into_any_element(),
            None => {
                let links = self.links.clone();
                let folder = self.root.join(crate::fsops::parent(&self.path));
                let root = self.root.clone();
                let view = TextView::markdown(
                    SharedString::from(format!("markdown-{}", cx.entity_id())),
                    self.text.clone(),
                )
                .markdown_extensions(MarkdownExtensions::default().frontmatter())
                .plugin(FrontmatterPlugin)
                .selectable(true)
                .scrollable(true)
                .image_source(move |uri| image_source(&root, &folder, uri.as_ref()))
                .on_link_click(move |url, _, _, cx| match resolve_link("", url) {
                    // Las web se abren ya; las del proyecto las resuelve la vista.
                    Link::Web(url) => cx.open_url(&url),
                    _ => {
                        links.try_send(url.clone()).ok();
                    }
                })
                .size_full()
                .px(px(40.0))
                .py(px(8.0))
                .text_size(px(15.0))
                .line_height(px(24.0));
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .child(div().size_full().max_w(px(900.0)).child(view))
                    .into_any_element()
            }
        };

        div()
            .key_context("MarkdownPreview")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::editor_bg())
            .text_color(palette::text())
            .child(header)
            .child(body)
    }
}

/// Imagen del documento: las de internet tal cual; las locales, relativas a la carpeta del
/// archivo (o a la raíz del proyecto si empiezan por `/`).
fn image_source(root: &Path, folder: &Path, uri: &str) -> ImageSource {
    if has_scheme(uri) {
        return ImageSource::from(uri.to_string());
    }
    let clean = decode(strip_suffixes(uri));
    let path = match clean.strip_prefix('/') {
        Some(rest) => root.join(rest),
        None => folder.join(&clean),
    };
    ImageSource::from(path)
}

#[derive(Debug, PartialEq)]
pub enum Link {
    /// http(s), mailto... los abre el sistema.
    Web(String),
    /// Ruta relativa a la raíz del proyecto.
    Project(String),
    /// Un ancla de la misma página o algo que sale del proyecto.
    Nowhere,
}

/// A dónde lleva un enlace escrito en el archivo `document` (ruta relativa).
pub fn resolve_link(document: &str, url: &str) -> Link {
    let url = url.trim();
    if has_scheme(url) {
        return Link::Web(url.to_string());
    }
    let target = decode(strip_suffixes(url));
    if target.is_empty() {
        return Link::Nowhere;
    }
    let joined = match target.strip_prefix('/') {
        Some(rest) => rest.to_string(),
        None => {
            let dir = crate::fsops::parent(document);
            if dir.is_empty() { target } else { format!("{dir}/{target}") }
        }
    };
    let mut parts: Vec<String> = Vec::new();
    for component in Path::new(&joined).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir if parts.pop().is_some() => {}
            Component::CurDir => {}
            _ => return Link::Nowhere,
        }
    }
    match parts.is_empty() {
        true => Link::Nowhere,
        false => Link::Project(parts.join("/")),
    }
}

fn has_scheme(url: &str) -> bool {
    url.contains("://") || url.starts_with("mailto:") || url.starts_with("data:")
}

/// Quita el `#ancla` y el `?consulta` de un enlace.
fn strip_suffixes(url: &str) -> &str {
    let end = url.find(['#', '?']).unwrap_or(url.len());
    &url[..end]
}

/// Deshace los `%20` y compañía de las rutas.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_markdown_files() {
        assert!(is_markdown("README.md"));
        assert!(is_markdown("docs/Guia.MARKDOWN"));
        assert!(!is_markdown("src/main.rs"));
        assert!(!is_markdown("md"));
    }

    #[test]
    fn resolves_links_relative_to_the_document() {
        assert_eq!(resolve_link("docs/a.md", "https://gpui.rs"), Link::Web("https://gpui.rs".into()));
        assert_eq!(resolve_link("a.md", "mailto:x@y.z"), Link::Web("mailto:x@y.z".into()));
        assert_eq!(resolve_link("docs/a.md", "b.md"), Link::Project("docs/b.md".into()));
        assert_eq!(resolve_link("docs/a.md", "./b.md#uso"), Link::Project("docs/b.md".into()));
        assert_eq!(resolve_link("docs/a.md", "../README.md"), Link::Project("README.md".into()));
        assert_eq!(resolve_link("docs/a.md", "/src/main.rs"), Link::Project("src/main.rs".into()));
        assert_eq!(resolve_link("a.md", "mis%20notas.md"), Link::Project("mis notas.md".into()));
        assert_eq!(resolve_link("a.md", "#instalar"), Link::Nowhere);
        assert_eq!(resolve_link("a.md", "../fuera.md"), Link::Nowhere);
    }

    #[test]
    fn finds_local_images_next_to_the_document() {
        let root = Path::new("/proyecto");
        let folder = root.join("docs");
        let local = |uri| match image_source(root, &folder, uri) {
            ImageSource::Resource(gpui::Resource::Path(path)) => path.to_path_buf(),
            _ => PathBuf::new(),
        };
        assert_eq!(local("img/a%20b.png"), PathBuf::from("/proyecto/docs/img/a b.png"));
        assert_eq!(local("/assets/logo.svg"), PathBuf::from("/proyecto/assets/logo.svg"));
        assert!(matches!(
            image_source(root, &folder, "https://x.com/a.png"),
            ImageSource::Resource(gpui::Resource::Uri(_))
        ));
    }
}
