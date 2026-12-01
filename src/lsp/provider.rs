//! Lo que el editor de `gpui-kit` pide (definición, ayuda, autocompletado), contestado
//! por los servidores de lenguaje del archivo.

use std::{
    cell::RefCell,
    collections::HashMap,
    ops::Range as Bytes,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{App, Task, Window};
use gpui_kit::component::input::{CompletionProvider, DefinitionProvider, HoverProvider, Rope};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionResponse, CompletionTextEdit,
    CompletionTriggerKind, GotoDefinitionResponse, Hover, InlineCompletionContext,
    InlineCompletionResponse, InsertTextFormat, Location, LocationLink, Range, TextEdit,
};
use serde_json::{Value, json};

use super::{
    Document,
    client::Client,
    convert::{lsp_to_offset, offset_to_editor, offset_to_lsp, range_to_editor, uri_to_path, word_start},
    snippet,
};
use crate::ghost::GhostProvider;

/// Sugerencias que se muestran como mucho en el menú.
const MAX_ITEMS: usize = 200;
/// Las primeras sugerencias se completan con el servidor (importaciones automáticas,
/// documentación) antes de mostrar el menú, sin hacerlo esperar más de esto.
const RESOLVE_ITEMS: usize = 20;
const RESOLVE_BUDGET: Duration = Duration::from_millis(350);

/// Sugerencias aceptables cuyo cursor no va al final del texto insertado (un fragmento
/// como `foo($1)`): texto completo que se insertará y lo que queda seleccionado en él.
/// El editor lo aplica al ver pasar la inserción (ver `EditorPane`).
pub type PendingCursor = Rc<RefCell<Vec<(String, Bytes<usize>)>>>;

fn position_params(doc: &Document, text: &str, offset: usize) -> Value {
    json!({
        "textDocument": { "uri": doc.uri },
        "position": offset_to_lsp(text, offset),
    })
}

/// Ir a la definición y ayuda al pasar el ratón, del servidor principal que las ofrezca.
pub struct Navigation {
    pub doc: Rc<Document>,
}

impl DefinitionProvider for Navigation {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let Some(client) = self.doc.client_with("/definitionProvider") else {
            return Task::ready(Ok(Vec::new()));
        };
        let text = text.to_string();
        self.doc.sync(&text);
        let request =
            client.request("textDocument/definition", position_params(&self.doc, &text, offset));
        let own = self.doc.path.clone();
        cx.background_executor().spawn(async move {
            let response: Option<GotoDefinitionResponse> = serde_json::from_value(request.await?)?;
            Ok(editor_links(response, &text, &own))
        })
    }
}

impl HoverProvider for Navigation {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let Some(client) = self.doc.client_with("/hoverProvider") else {
            return Task::ready(Ok(None));
        };
        let text = text.to_string();
        self.doc.sync(&text);
        let request = client.request("textDocument/hover", position_params(&self.doc, &text, offset));
        cx.background_executor().spawn(async move {
            let mut hover: Option<Hover> = serde_json::from_value(request.await?)?;
            if let Some(hover) = hover.as_mut() {
                hover.range = hover.range.map(|range| range_to_editor(&text, range));
            }
            Ok(hover)
        })
    }
}

fn link_from(location: Location) -> LocationLink {
    LocationLink {
        origin_selection_range: None,
        target_uri: location.uri,
        target_range: location.range,
        target_selection_range: location.range,
    }
}

/// Destinos con las columnas del editor. Los de otros archivos se convierten con el texto
/// de ese archivo, que se lee del disco.
fn editor_links(response: Option<GotoDefinitionResponse>, text: &str, own: &Path) -> Vec<LocationLink> {
    let links = match response {
        None => Vec::new(),
        Some(GotoDefinitionResponse::Scalar(location)) => vec![link_from(location)],
        Some(GotoDefinitionResponse::Array(locations)) => {
            locations.into_iter().map(link_from).collect()
        }
        Some(GotoDefinitionResponse::Link(links)) => links,
    };
    let mut files: HashMap<PathBuf, Option<String>> = HashMap::new();
    links
        .into_iter()
        .map(|mut link| {
            link.origin_selection_range =
                link.origin_selection_range.map(|range| range_to_editor(text, range));
            let target = uri_to_path(link.target_uri.as_str());
            let target_text = match target {
                Some(path) if path == own => Some(text),
                Some(path) => files
                    .entry(path.clone())
                    .or_insert_with(|| std::fs::read_to_string(&path).ok())
                    .as_deref(),
                None => None,
            };
            if let Some(target_text) = target_text {
                link.target_range = range_to_editor(target_text, link.target_range);
                link.target_selection_range =
                    range_to_editor(target_text, link.target_selection_range);
            }
            link
        })
        .collect()
}

/// Autocompletado de los servidores en el menú, y sugerencias fantasma de Claude en línea.
pub struct CodeCompletion {
    pub doc: Option<Rc<Document>>,
    pub ghost: GhostProvider,
    pub pending: PendingCursor,
}

/// Lo que pide un servidor cuando se escribió `previous` justo antes del cursor.
fn completion_context(client: &Client, previous: Option<&str>) -> Value {
    match previous.filter(|ch| client.trigger_characters().iter().any(|t| t == ch)) {
        Some(ch) => json!({
            "triggerKind": CompletionTriggerKind::TRIGGER_CHARACTER,
            "triggerCharacter": ch,
        }),
        None => json!({ "triggerKind": CompletionTriggerKind::INVOKED }),
    }
}

/// Completa las primeras sugerencias con `completionItem/resolve`, sin pasarse de tiempo:
/// las que no lleguen a tiempo se quedan como estaban.
async fn resolve_top(
    items: &mut [(usize, CompletionItem)],
    clients: &[Arc<Client>],
    executor: &gpui::BackgroundExecutor,
) {
    let requests: Vec<_> = items
        .iter()
        .take(RESOLVE_ITEMS)
        .enumerate()
        .filter(|(_, (client, item))| {
            item.additional_text_edits.is_none()
                && clients[*client].supports("/completionProvider/resolveProvider")
        })
        .filter_map(|(index, (client, item))| {
            let params = serde_json::to_value(item).ok()?;
            Some((index, clients[*client].request("completionItem/resolve", params)))
        })
        .collect();
    let deadline = Instant::now() + RESOLVE_BUDGET;
    for (index, request) in requests {
        let timer = executor.timer(deadline.saturating_duration_since(Instant::now()));
        let reply = futures_lite::future::or(async { request.await.ok() }, async {
            timer.await;
            None
        })
        .await;
        let Some(reply) = reply else { continue };
        if let Ok(resolved) = serde_json::from_value::<CompletionItem>(reply) {
            items[index].1 = resolved;
        }
    }
}

impl CompletionProvider for CodeCompletion {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let Some(doc) = self.doc.as_ref() else {
            return self.ghost.completions(text, offset, trigger, window, cx);
        };
        let empty = || Task::ready(Ok(CompletionResponse::Array(Vec::new())));
        let text = text.to_string();
        if offset > text.len() || !text.is_char_boundary(offset) {
            return empty();
        }
        let clients: Vec<Arc<Client>> = doc
            .clients
            .iter()
            .filter(|client| client.supports("/completionProvider"))
            .cloned()
            .collect();
        if clients.is_empty() {
            return empty();
        }
        doc.sync(&text);

        let start = word_start(&text, offset);
        // Justo tras un `.` (u otro disparador) se pide en su nombre; si no, a mano.
        let previous = (start == offset)
            .then(|| text[..start].chars().next_back().map(String::from))
            .flatten();
        let requests: Vec<_> = clients
            .iter()
            .map(|client| {
                let mut params = position_params(doc, &text, offset);
                params["context"] = completion_context(client, previous.as_deref());
                client.request("textDocument/completion", params)
            })
            .collect();

        let executor = cx.background_executor().clone();
        let work = cx.background_executor().spawn(async move {
            let mut items: Vec<(usize, CompletionItem)> = Vec::new();
            for (index, request) in requests.into_iter().enumerate() {
                let Ok(reply) = request.await else { continue };
                let list = match serde_json::from_value::<Option<CompletionResponse>>(reply) {
                    Ok(Some(CompletionResponse::Array(list))) => list,
                    Ok(Some(CompletionResponse::List(list))) => list.items,
                    _ => continue,
                };
                items.extend(list.into_iter().map(|item| (index, item)));
            }
            let mut items = rank(items, &text[start..offset]);
            resolve_top(&mut items, &clients, &executor).await;
            let mut pending = Vec::new();
            let items = items
                .into_iter()
                .map(|(_, item)| {
                    let (item, cursor) = editor_item(item, &text, start..offset);
                    pending.extend(cursor);
                    item
                })
                .collect::<Vec<_>>();
            (items, pending)
        });

        let shared = self.pending.clone();
        cx.spawn(async move |_| {
            let (items, pending) = work.await;
            *shared.borrow_mut() = pending;
            Ok(CompletionResponse::Array(items))
        })
    }

    fn inline_completion(
        &self,
        rope: &Rope,
        offset: usize,
        trigger: InlineCompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<InlineCompletionResponse>> {
        self.ghost.inline_completion(rope, offset, trigger, window, cx)
    }

    fn inline_completion_debounce(&self) -> Duration {
        self.ghost.inline_completion_debounce()
    }

    fn is_completion_trigger(&self, offset: usize, new_text: &str, cx: &mut App) -> bool {
        let Some(doc) = self.doc.as_ref() else {
            return self.ghost.is_completion_trigger(offset, new_text, cx);
        };
        match new_text.chars().next_back() {
            Some(ch) if ch.is_alphanumeric() || ch == '_' || ch == '$' => true,
            Some(_) => doc.clients.iter().any(|client| {
                client.trigger_characters().iter().any(|t| new_text.ends_with(t.as_str()))
            }),
            None => false,
        }
    }
}

/// Filtra por lo ya escrito (primero las que empiezan igual, luego las que contienen sus
/// letras en orden) y ordena como pide cada servidor.
fn rank(items: Vec<(usize, CompletionItem)>, typed: &str) -> Vec<(usize, CompletionItem)> {
    let typed = typed.to_lowercase();
    let mut ranked: Vec<(u8, usize, CompletionItem)> = items
        .into_iter()
        .filter_map(|(client, item)| {
            let key = item.filter_text.as_deref().unwrap_or(&item.label).to_lowercase();
            let rank = if key.starts_with(&typed) {
                0
            } else if is_subsequence(&typed, &key) {
                1
            } else {
                return None;
            };
            Some((rank, client, item))
        })
        .collect();
    ranked.sort_by(|(rank_a, client_a, a), (rank_b, client_b, b)| {
        let key_a = a.sort_text.as_deref().unwrap_or(&a.label);
        let key_b = b.sort_text.as_deref().unwrap_or(&b.label);
        rank_a.cmp(rank_b).then(client_a.cmp(client_b)).then_with(|| key_a.cmp(key_b))
    });
    ranked.truncate(MAX_ITEMS);
    ranked.into_iter().map(|(_, client, item)| (client, item)).collect()
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut rest = haystack.chars();
    needle.chars().all(|ch| rest.any(|other| other == ch))
}

/// Deja la sugerencia como una sola edición en columnas del editor, que es lo único que
/// sabe aplicar: el fragmento ya convertido en texto, y las ediciones adicionales (las
/// importaciones automáticas, arriba del archivo) unidas a ella. Devuelve también dónde
/// debe quedar el cursor si no es al final.
fn editor_item(
    mut item: CompletionItem,
    text: &str,
    word: Bytes<usize>,
) -> (CompletionItem, Option<(String, Bytes<usize>)>) {
    let bytes = |range: Range| {
        let start = lsp_to_offset(text, range.start);
        start..lsp_to_offset(text, range.end).max(start)
    };
    let (mut range, raw) = match item.text_edit.take() {
        Some(CompletionTextEdit::Edit(edit)) => (bytes(edit.range), edit.new_text),
        Some(CompletionTextEdit::InsertAndReplace(edit)) => (bytes(edit.replace), edit.new_text),
        None => (word, item.insert_text.take().unwrap_or_else(|| item.label.clone())),
    };
    let (mut new_text, mut selection) = match item.insert_text_format {
        Some(InsertTextFormat::SNIPPET) => {
            let expanded = snippet::expand(&raw);
            (expanded.text, expanded.selection)
        }
        _ => {
            let end = raw.len();
            (raw, end..end)
        }
    };

    // Ediciones que terminan antes de la principal: se funden con ella en una sola.
    let mut extra: Vec<(Bytes<usize>, String)> = item
        .additional_text_edits
        .take()
        .unwrap_or_default()
        .into_iter()
        .map(|edit| (bytes(edit.range), edit.new_text))
        .filter(|(edit, _)| edit.end <= range.start)
        .collect();
    extra.sort_by_key(|(edit, _)| edit.start);
    if let Some(span_start) = extra.first().map(|(edit, _)| edit.start) {
        let mut prefix = String::new();
        let mut at = span_start;
        for (edit, inserted) in extra {
            if edit.start < at {
                continue; // se solapa con la anterior
            }
            prefix.push_str(&text[at..edit.start]);
            prefix.push_str(&inserted);
            at = edit.end;
        }
        prefix.push_str(&text[at..range.start]);
        selection = selection.start + prefix.len()..selection.end + prefix.len();
        new_text.insert_str(0, &prefix);
        range.start = span_start;
    }

    let editor_range =
        Range::new(offset_to_editor(text, range.start), offset_to_editor(text, range.end));
    item.text_edit = Some(CompletionTextEdit::Edit(TextEdit::new(editor_range, new_text.clone())));
    item.insert_text = None;
    item.insert_text_format = Some(InsertTextFormat::PLAIN_TEXT);
    let at_end = selection.is_empty() && selection.start == new_text.len();
    (item, (!at_end).then_some((new_text, selection)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{Position, Uri};
    use std::str::FromStr;

    fn item(label: &str) -> CompletionItem {
        CompletionItem { label: label.into(), ..Default::default() }
    }

    fn edit_of(item: &CompletionItem) -> &TextEdit {
        match &item.text_edit {
            Some(CompletionTextEdit::Edit(edit)) => edit,
            _ => panic!("sin edición"),
        }
    }

    #[test]
    fn filters_by_the_typed_word_and_replaces_it() {
        let text = "const x = useSt";
        let offset = text.len();
        let start = word_start(text, offset);
        let items = ["useEffect", "useState", "useSyncExternalStore", "map"]
            .map(|label| (0, item(label)))
            .to_vec();
        let ranked = rank(items, &text[start..offset]);
        let labels: Vec<&str> = ranked.iter().map(|(_, item)| item.label.as_str()).collect();
        assert_eq!(labels, ["useState", "useSyncExternalStore"]);

        let (item, cursor) = editor_item(ranked[0].1.clone(), text, start..offset);
        let edit = edit_of(&item);
        assert_eq!(edit.new_text, "useState");
        assert_eq!(edit.range, Range::new(Position::new(0, 10), Position::new(0, 15)));
        assert_eq!(cursor, None);
    }

    #[test]
    fn after_a_dot_everything_is_offered() {
        assert_eq!(rank(vec![(0, item("b")), (1, item("a"))], "").len(), 2);
    }

    #[test]
    fn snippets_become_text_with_the_cursor_inside() {
        let text = "fn main() { prin }";
        let start = text.find("prin").unwrap();
        let mut snippet = item("println!");
        snippet.insert_text = Some("println!(\"$0\")".into());
        snippet.insert_text_format = Some(InsertTextFormat::SNIPPET);
        let (item, cursor) = editor_item(snippet, text, start..start + 4);
        assert_eq!(edit_of(&item).new_text, "println!(\"\")");
        assert_eq!(cursor, Some(("println!(\"\")".to_string(), 10..10)));
    }

    #[test]
    fn auto_imports_are_merged_into_the_completion() {
        let text = "import a from 'a';\n\nconst x = useSt";
        let start = text.find("useSt").unwrap();
        let mut completion = item("useState");
        completion.additional_text_edits = Some(vec![TextEdit::new(
            Range::new(Position::new(1, 0), Position::new(1, 0)),
            "import { useState } from 'react';\n".into(),
        )]);
        let (item, cursor) = editor_item(completion, text, start..text.len());
        let edit = edit_of(&item);
        // Desde la línea de la importación hasta el final de la palabra escrita.
        assert_eq!(edit.range, Range::new(Position::new(1, 0), Position::new(2, 15)));
        assert_eq!(edit.new_text, "import { useState } from 'react';\n\nconst x = useState");
        assert_eq!(cursor, None);
    }

    #[test]
    fn definition_targets_in_this_file_use_editor_columns() {
        let text = "let 😀 = 1;\nfn target() {}\n";
        let own = Path::new("/p/a.rs");
        let location = Location {
            uri: Uri::from_str("file:///p/a.rs").unwrap(),
            range: Range::new(Position::new(0, 4), Position::new(0, 6)),
        };
        let links = editor_links(Some(GotoDefinitionResponse::Scalar(location)), text, own);
        // El emoji son dos unidades UTF-16 pero un solo carácter.
        assert_eq!(links[0].target_selection_range.end, Position::new(0, 5));
    }
}
