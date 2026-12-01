//! Sugerencias fantasma: mientras escribes, Claude propone cómo sigue el código y aparece
//! en gris junto al cursor; Tab lo acepta.
//!
//! El editor de `gpui-kit` ya sabe pedir, pintar y aceptar la sugerencia; aquí solo está
//! quien la calcula, usando Claude Code con la sesión del usuario (ver `claude.rs`).

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Duration,
};

use anyhow::Result;
use gpui::{App, Task, Window};
use gpui_kit::component::input::{CompletionProvider, Rope};
use lsp_types::{
    CompletionContext, CompletionResponse, InlineCompletionContext, InlineCompletionItem,
    InlineCompletionResponse,
};

use crate::claude;

/// Contexto que se envía: bastante antes del cursor, poco después.
const BEFORE_BYTES: usize = 6_000;
const AFTER_BYTES: usize = 1_500;
const MAX_LINES: usize = 12;
/// Pausa al teclear antes de pedir nada. Cada petición lanza un proceso y cuenta contra
/// el uso de la suscripción, así que es más larga que en un autocompletado local.
const DEBOUNCE: Duration = Duration::from_millis(700);

const SYSTEM_PROMPT: &str = "\
Eres el autocompletado de un editor de código. Recibes un archivo con la marca <cursor/> en \
la posición del cursor. Responde ÚNICAMENTE con el texto que debe insertarse ahí para \
continuar el código de forma natural: como mucho unas pocas líneas, sin explicaciones y sin \
bloques Markdown (nada de ```). No repitas texto que ya está antes o después del cursor. Si \
no hay una continuación clara, responde con una cadena vacía.";

static ENABLED: AtomicBool = AtomicBool::new(true);
static BUSY: AtomicUsize = AtomicUsize::new(0);

fn store() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config").join("s-ide").join("ghost"))
}

/// Lee la preferencia guardada (activadas por defecto).
pub fn load() {
    let saved = store().and_then(|path| std::fs::read_to_string(path).ok());
    ENABLED.store(saved.as_deref().map(str::trim) != Some("off"), Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn toggle() {
    let enabled = !enabled();
    ENABLED.store(enabled, Ordering::Relaxed);
    if let Some(store) = store() {
        if let Some(parent) = store.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(store, if enabled { "on" } else { "off" });
    }
}

/// ¿Hay una sugerencia calculándose ahora mismo?
pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed) > 0
}

/// Modelo para las sugerencias: `SIDE_GHOST_MODEL`, o Haiku (el más rápido).
fn model() -> String {
    std::env::var("SIDE_GHOST_MODEL").unwrap_or_else(|_| "haiku".to_string())
}

/// Cuenta una petición en curso mientras viva, aunque se cancele a medias.
struct BusyGuard;

impl BusyGuard {
    fn new() -> Self {
        BUSY.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct GhostProvider {
    /// Ruta relativa del archivo, para dar contexto a Claude.
    pub path: String,
    pub cwd: PathBuf,
}

impl CompletionProvider for GhostProvider {
    // Sin menú de autocompletado: solo sugerencias en línea.
    fn completions(
        &self,
        _: &Rope,
        _: usize,
        _: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        Task::ready(Ok(CompletionResponse::Array(Vec::new())))
    }

    fn is_completion_trigger(&self, _: usize, _: &str, _: &mut App) -> bool {
        false
    }

    fn inline_completion_debounce(&self) -> Duration {
        DEBOUNCE
    }

    fn inline_completion(
        &self,
        rope: &Rope,
        offset: usize,
        _: InlineCompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<InlineCompletionResponse>> {
        let nothing = || Task::ready(Ok(InlineCompletionResponse::Array(Vec::new())));
        if !enabled() {
            return nothing();
        }
        let text = rope.to_string();
        if offset > text.len() || !text.is_char_boundary(offset) || !worth_asking(&text, offset) {
            return nothing();
        }
        let prompt = build_prompt(&self.path, &text, offset);
        let request = match claude::ask(&self.cwd, SYSTEM_PROMPT, prompt, &model()) {
            Ok(request) => request,
            Err(_) => return nothing(),
        };

        // Si el usuario sigue escribiendo, el editor suelta esta tarea y con ella la
        // petición: el proceso de Claude se mata y no se espera una respuesta inútil.
        cx.spawn(async move |cx| {
            let _busy = BusyGuard::new();
            let _ = cx.update(|cx| cx.refresh_windows());
            let mut reply = None;
            while let Ok(event) = request.events.recv().await {
                if let claude::Event::Finished(result) = event {
                    reply = result.ok();
                }
            }
            drop(_busy);
            let _ = cx.update(|cx| cx.refresh_windows());

            let suggestion = reply.and_then(|reply| clean_suggestion(&reply, &text, offset));
            let items = suggestion
                .map(|insert_text| InlineCompletionItem {
                    insert_text,
                    filter_text: None,
                    range: None,
                    command: None,
                    insert_text_format: None,
                })
                .into_iter()
                .collect();
            Ok(InlineCompletionResponse::Array(items))
        })
    }
}

/// Solo se pide sugerencia al final de una línea (o ante cierres como `)` o `}`), y
/// nunca en un archivo vacío: a media línea casi nunca acierta y gastaría uso.
fn worth_asking(text: &str, offset: usize) -> bool {
    if text[..offset].trim().is_empty() {
        return false;
    }
    let rest_of_line = text[offset..].lines().next().unwrap_or("");
    rest_of_line.chars().all(|ch| ch.is_whitespace() || matches!(ch, ')' | ']' | '}' | ';' | ','))
}

fn build_prompt(path: &str, text: &str, offset: usize) -> String {
    let mut start = offset.saturating_sub(BEFORE_BYTES);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (offset + AFTER_BYTES).min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    format!(
        "Archivo: {path}\n\n<archivo>\n{}<cursor/>{}\n</archivo>",
        &text[start..offset],
        &text[offset..end]
    )
}

/// Deja la respuesta lista para insertar: sin envoltorios, sin repetir lo que ya está
/// escrito alrededor del cursor, y acotada. `None` si no queda nada útil.
fn clean_suggestion(reply: &str, text: &str, offset: usize) -> Option<String> {
    let mut suggestion = crate::inline_chat::clean_reply(reply);

    // A veces repite el principio de la línea actual antes de continuarla.
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let typed = text[line_start..offset].trim_start();
    if !typed.is_empty() {
        if let Some(rest) = suggestion.trim_start().strip_prefix(typed) {
            suggestion = rest.to_string();
        }
    }

    // O termina con lo que ya hay justo después del cursor.
    let rest_of_line = text[offset..].lines().next().unwrap_or("").trim();
    if !rest_of_line.is_empty() {
        if let Some(without) = suggestion.trim_end().strip_suffix(rest_of_line) {
            suggestion = without.to_string();
        }
    }

    let lines: Vec<&str> = suggestion.lines().take(MAX_LINES).collect();
    let suggestion = lines.join("\n");
    let suggestion = suggestion.trim_end();
    (!suggestion.trim().is_empty()).then(|| suggestion.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_at_the_end_of_a_line_with_something_written() {
        let text = "fn main() {\n    let total = \n}\n";
        let end_of_line = text.find("= ").unwrap() + 2;
        assert!(worth_asking(text, end_of_line));
        assert!(!worth_asking(text, 3)); // a media palabra
        assert!(worth_asking("call(arg)", 8)); // antes de un cierre
        assert!(!worth_asking("", 0));
        assert!(!worth_asking("\n\n", 1));
    }

    #[test]
    fn prompt_marks_the_cursor_and_bounds_the_context() {
        let prompt = build_prompt("a.rs", "let a = ;\n", 8);
        assert!(prompt.contains("<archivo>\nlet a = <cursor/>;\n\n</archivo>"));

        let long = "ñ".repeat(10_000);
        let prompt = build_prompt("a.rs", &long, 10_000);
        assert!(prompt.len() < BEFORE_BYTES + AFTER_BYTES + 200);
    }

    #[test]
    fn strips_what_is_already_around_the_cursor() {
        let text = "    let total = compute(;\n";
        let offset = text.find(';').unwrap();
        // Repite el inicio de la línea y el cierre que ya existe.
        assert_eq!(
            clean_suggestion("let total = compute(a, b);", text, offset).as_deref(),
            Some("a, b)")
        );
        assert_eq!(clean_suggestion("a, b)", text, offset).as_deref(), Some("a, b)"));
    }

    #[test]
    fn drops_empty_replies_and_limits_length() {
        assert_eq!(clean_suggestion("  \n", "x = ", 4), None);
        assert_eq!(clean_suggestion("```\n```", "x = ", 4), None);
        let long = (0..40).map(|n| format!("linea {n}")).collect::<Vec<_>>().join("\n");
        let cleaned = clean_suggestion(&long, "x = ", 4).unwrap();
        assert_eq!(cleaned.lines().count(), MAX_LINES);
        assert_eq!(clean_suggestion("```py\n1 + 2\n```", "x = ", 4).as_deref(), Some("1 + 2"));
    }
}
