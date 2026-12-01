//! Proceso de un servidor de lenguaje y su protocolo JSON-RPC por stdin/stdout.
//!
//! Tres hilos por servidor: uno escribe (primero el `initialize`, y solo cuando el servidor
//! responde, el resto de mensajes en orden), otro lee y reparte las respuestas, y otro
//! vacía stderr para que el servidor nunca se bloquee escribiendo ahí.

use std::{
    collections::HashMap,
    future::Future,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc,
    },
};

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};

use super::{config::Server, convert::path_to_uri};

type Reply = std::result::Result<Value, String>;
type Pending = Arc<Mutex<HashMap<i64, async_channel::Sender<Reply>>>>;
/// Diagnósticos publicados: (servidor, lista LSP sin convertir).
pub type DiagnosticsSender = async_channel::Sender<(String, Value)>;
type Listeners = Arc<Mutex<HashMap<String, DiagnosticsSender>>>;

pub struct Client {
    pub name: String,
    pub command: String,
    outgoing: mpsc::Sender<Value>,
    pending: Pending,
    next_id: AtomicI64,
    alive: Arc<AtomicBool>,
    /// Capacidades que anunció el servidor al inicializarse.
    capabilities: Arc<Mutex<Option<Value>>>,
    /// Quién quiere los diagnósticos de cada archivo abierto, por URI.
    listeners: Listeners,
    child: Mutex<Child>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Ok(child) = self.child.get_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Ubica el ejecutable del servidor. Una app abierta desde el Finder no hereda el PATH de
/// la terminal, así que se miran también las carpetas donde suelen instalarse.
pub fn locate(command: &str) -> Option<PathBuf> {
    let expanded = match (command.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(command),
    };
    if command.contains('/') {
        return expanded.is_file().then_some(expanded);
    }
    if let Some(found) = crate::claude::find_binary(command, None) {
        return Some(found);
    }
    extra_dirs().into_iter().map(|dir| dir.join(command)).find(|path| path.is_file())
}

fn extra_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = [
        ".cargo/bin",
        ".bun/bin",
        ".volta/bin",
        ".npm-global/bin",
        ".local/share/pnpm",
        "Library/pnpm",
        "go/bin",
        ".deno/bin",
    ]
    .iter()
    .map(|dir| home.join(dir))
    .collect();
    // nvm: la versión de Node más reciente primero.
    if let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut versions: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        versions.sort();
        dirs.extend(versions.into_iter().rev().map(|version| version.join("bin")));
    }
    dirs
}

/// PATH para el servidor: su propia carpeta primero (los servidores de npm son scripts
/// `#!/usr/bin/env node` y necesitan encontrar `node` junto a ellos), luego el heredado.
pub fn server_path(binary: &Path) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = binary.parent().map(Path::to_path_buf).into_iter().collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    dirs.extend(extra_dirs());
    std::env::join_paths(dirs).unwrap_or_default()
}

fn write_message(out: &mut impl Write, message: &Value) -> std::io::Result<()> {
    let body = message.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

/// Lee un mensaje (`None` al cerrarse la salida del servidor).
fn read_message(input: &mut impl BufRead) -> Option<Value> {
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            if input.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse::<usize>().ok();
            }
        }
        let Some(length) = length else { continue };
        let mut body = vec![0; length];
        input.read_exact(&mut body).ok()?;
        if let Ok(message) = serde_json::from_slice(&body) {
            return Some(message);
        }
    }
}

/// Respuesta a las peticiones que hace el servidor. A `workspace/configuration` se le
/// contesta "sin configuración" por cada sección; al resto, que sí.
fn answer_server_request(method: &str, params: Option<&Value>) -> Value {
    match method {
        "workspace/configuration" => {
            let count = params
                .and_then(|params| params.get("items"))
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            Value::Array(vec![Value::Null; count])
        }
        _ => Value::Null,
    }
}

fn initialize_params(root: &Path, server: &Server) -> Value {
    let uri = path_to_uri(root);
    let name = root.file_name().and_then(|name| name.to_str()).unwrap_or("proyecto");
    json!({
        "processId": std::process::id(),
        "clientInfo": { "name": "S-IDE" },
        "rootUri": uri,
        "rootPath": root,
        "workspaceFolders": [{ "uri": uri, "name": name }],
        "initializationOptions": server.initialization_options,
        "capabilities": {
            "general": { "positionEncodings": ["utf-16"] },
            "workspace": { "configuration": true, "workspaceFolders": true },
            "window": { "workDoneProgress": true },
            "textDocument": {
                "synchronization": { "didSave": true },
                "completion": {
                    // El editor no expande fragmentos con `$1`: se piden en texto plano.
                    // Los fragmentos (`foo($1)`) se convierten en texto y cursor al aceptarlos.
                    "completionItem": {
                        "snippetSupport": true,
                        "labelDetailsSupport": true,
                        "documentationFormat": ["markdown", "plaintext"],
                        "resolveSupport": {
                            "properties": ["additionalTextEdits", "documentation", "detail"]
                        }
                    },
                    "contextSupport": true
                },
                "hover": { "contentFormat": ["markdown", "plaintext"] },
                "definition": { "linkSupport": true },
                "publishDiagnostics": {},
                "diagnostic": { "dynamicRegistration": false }
            }
        }
    })
}

impl Client {
    pub fn start(server: &Server, binary: &Path, root: &Path) -> Result<Arc<Self>> {
        let mut child = Command::new(binary)
            .args(&server.args)
            .current_dir(root)
            .env("PATH", server_path(binary))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("no se pudo arrancar {}", binary.display()))?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            bail!("el servidor {} no expuso sus tuberías", server.name);
        };

        let (outgoing, queue) = mpsc::channel::<Value>();
        let pending: Pending = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let capabilities: Arc<Mutex<Option<Value>>> = Arc::default();
        let listeners: Listeners = Arc::default();

        // Lector: respuestas a sus esperas, peticiones del servidor contestadas al momento.
        {
            let pending = pending.clone();
            let alive = alive.clone();
            let outgoing = outgoing.clone();
            let listeners = listeners.clone();
            let name = server.name.clone();
            std::thread::Builder::new().name(format!("lsp-{}-read", server.name)).spawn(
                move || {
                    let mut input = BufReader::new(stdout);
                    while let Some(message) = read_message(&mut input) {
                        let id = message.get("id").cloned();
                        match (message.get("method").and_then(Value::as_str), id) {
                            (Some(method), Some(id)) => {
                                let result = answer_server_request(method, message.get("params"));
                                let _ = outgoing
                                    .send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
                            }
                            (None, Some(id)) => {
                                let Some(id) = id.as_i64() else { continue };
                                let Some(waiter) = pending.lock().unwrap().remove(&id) else {
                                    continue;
                                };
                                let reply = match message.get("error") {
                                    Some(error) => Err(error
                                        .get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("error del servidor")
                                        .to_string()),
                                    None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
                                };
                                let _ = waiter.try_send(reply);
                            }
                            (Some("textDocument/publishDiagnostics"), None) => {
                                let params = message.get("params");
                                let uri = params.and_then(|p| p.get("uri")).and_then(Value::as_str);
                                let listener =
                                    uri.and_then(|uri| listeners.lock().unwrap().get(uri).cloned());
                                if let Some(listener) = listener {
                                    let list = params
                                        .and_then(|p| p.get("diagnostics"))
                                        .cloned()
                                        .unwrap_or(Value::Array(Vec::new()));
                                    let _ = listener.try_send((name.clone(), list));
                                }
                            }
                            // Otras notificaciones (progreso, registros): no se usan.
                            _ => {}
                        }
                    }
                    alive.store(false, Ordering::Relaxed);
                    // Quien siguiera esperando recibe un error en lugar de quedarse colgado.
                    pending.lock().unwrap().clear();
                },
            )?;
        }

        std::thread::Builder::new().name(format!("lsp-{}-stderr", server.name)).spawn(
            move || {
                let _ = std::io::copy(&mut BufReader::new(stderr), &mut std::io::sink());
            },
        )?;

        // Escritor: hace el saludo y después vacía la cola en orden.
        {
            let (init_tx, init_rx) = async_channel::bounded::<Reply>(1);
            pending.lock().unwrap().insert(0, init_tx);
            let init = json!({
                "jsonrpc": "2.0",
                "id": 0,
                "method": "initialize",
                "params": initialize_params(root, server),
            });
            let alive = alive.clone();
            let capabilities = capabilities.clone();
            std::thread::Builder::new().name(format!("lsp-{}-write", server.name)).spawn(
                move || {
                    if write_message(&mut stdin, &init).is_err() {
                        alive.store(false, Ordering::Relaxed);
                        return;
                    }
                    match init_rx.recv_blocking() {
                        Ok(Ok(result)) => {
                            *capabilities.lock().unwrap() = result.get("capabilities").cloned();
                        }
                        _ => {
                            alive.store(false, Ordering::Relaxed);
                            return;
                        }
                    }
                    let initialized =
                        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} });
                    if write_message(&mut stdin, &initialized).is_err() {
                        return;
                    }
                    while let Ok(message) = queue.recv() {
                        if write_message(&mut stdin, &message).is_err() {
                            break;
                        }
                    }
                },
            )?;
        }

        Ok(Arc::new(Self {
            name: server.name.clone(),
            command: server.command.clone(),
            outgoing,
            pending,
            next_id: AtomicI64::new(1),
            alive,
            capabilities,
            listeners,
            child: Mutex::new(child),
        }))
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn notify(&self, method: &str, params: Value) {
        let _ = self.outgoing.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Envía una petición; el futuro se resuelve con el `result` de la respuesta.
    pub fn request(
        &self,
        method: &str,
        params: Value,
    ) -> impl Future<Output = Result<Value>> + Send + 'static {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = async_channel::bounded::<Reply>(1);
        let sent = self.is_alive() && {
            self.pending.lock().unwrap().insert(id, tx);
            self.outgoing
                .send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
                .is_ok()
        };
        let name = self.name.clone();
        async move {
            if !sent {
                bail!("el servidor {name} no está disponible");
            }
            match rx.recv().await {
                Ok(reply) => reply.map_err(|error| anyhow!("{name}: {error}")),
                Err(_) => bail!("el servidor {name} se cerró"),
            }
        }
    }

    /// ¿Anunció el servidor esta capacidad? (`/definitionProvider`, por ejemplo). Mientras
    /// se inicializa se supone que sí: la petición esperará en la cola.
    pub fn supports(&self, pointer: &str) -> bool {
        match self.capabilities.lock().unwrap().as_ref() {
            None => true,
            Some(caps) => {
                !matches!(caps.pointer(pointer), None | Some(Value::Null) | Some(Value::Bool(false)))
            }
        }
    }

    /// Servidores con diagnósticos "a demanda" (TypeScript 7): se le piden los del archivo
    /// y se entregan como si los hubiera publicado. Espera a que termine de inicializarse
    /// para saber si los ofrece.
    pub fn pull_diagnostics(self: &Arc<Self>, uri: &str) {
        let client = self.clone();
        let uri = uri.to_string();
        let _ = std::thread::Builder::new().name(format!("lsp-{}-pull", self.name)).spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while client.capabilities.lock().unwrap().is_none() {
                if !client.is_alive() || std::time::Instant::now() > deadline {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if !client.supports("/diagnosticProvider") {
                return;
            }
            let request = client.request(
                "textDocument/diagnostic",
                json!({ "textDocument": { "uri": uri } }),
            );
            let Ok(report) = futures_lite::future::block_on(request) else { return };
            // Un informe "sin cambios" deja los anteriores como están.
            if report.get("kind").and_then(Value::as_str) != Some("full") {
                return;
            }
            let items = report.get("items").cloned().unwrap_or(Value::Array(Vec::new()));
            let listener = client.listeners.lock().unwrap().get(&uri).cloned();
            if let Some(listener) = listener {
                let _ = listener.try_send((client.name.clone(), items));
            }
        });
    }

    pub fn listen(&self, uri: &str, sender: DiagnosticsSender) {
        self.listeners.lock().unwrap().insert(uri.to_string(), sender);
    }

    pub fn unlisten(&self, uri: &str) {
        self.listeners.lock().unwrap().remove(uri);
    }

    /// Caracteres que abren el autocompletado según el servidor (`.`, `:`, `<`...).
    pub fn trigger_characters(&self) -> Vec<String> {
        self.capabilities
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|caps| caps.pointer("/completionProvider/triggerCharacters"))
            .and_then(Value::as_array)
            // Algunos anuncian el espacio: abriría el menú en cada palabra.
            .map(|chars| {
                chars
                    .iter()
                    .filter_map(|c| c.as_str().filter(|c| !c.trim().is_empty()).map(str::to_string))
                    .collect()
            })
            .unwrap_or_else(|| vec![".".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_through_the_framing() {
        let mut buffer = Vec::new();
        write_message(&mut buffer, &json!({ "id": 1, "result": "ñ" })).unwrap();
        write_message(&mut buffer, &json!({ "method": "x" })).unwrap();
        let mut input = BufReader::new(buffer.as_slice());
        assert_eq!(read_message(&mut input), Some(json!({ "id": 1, "result": "ñ" })));
        assert_eq!(read_message(&mut input), Some(json!({ "method": "x" })));
        assert_eq!(read_message(&mut input), None);
    }

    fn block_on<T>(future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        loop {
            if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            assert!(std::time::Instant::now() < deadline, "el servidor no respondió a tiempo");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Arranca clangd (viene con las herramientas de Xcode) sobre un proyecto C temporal y
    /// pide una definición de verdad: `cargo test real_server -- --ignored`.
    #[test]
    #[ignore]
    fn real_server_finds_a_definition() {
        let root = std::env::temp_dir().join(format!("side-lsp-real-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("main.c");
        let text = "int doble(int x) { return x * 2; }\nint main(void) { return doble(2); }\n";
        std::fs::write(&file, text).unwrap();

        let binary = locate("clangd").expect("clangd instalado");
        let config = super::super::config::Config::merged(None);
        let client = Client::start(config.server_for("c").unwrap(), &binary, &root).unwrap();
        let uri = path_to_uri(&file);
        client.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "c", "version": 1, "text": text } }),
        );
        let offset = text.rfind("doble").unwrap() + 1;
        let position = super::super::convert::offset_to_lsp(text, offset);
        let reply = block_on(client.request(
            "textDocument/definition",
            json!({ "textDocument": { "uri": uri }, "position": position }),
        ))
        .unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let reply = reply.to_string();
        assert!(reply.contains("main.c") && reply.contains(r#""line":0"#), "{reply}");
        assert!(client.trigger_characters().contains(&".".to_string()));
    }

    /// Formato pedido al servidor (clangd usa clang-format) y aplicado al texto:
    /// `cargo test real_server_formats -- --ignored`.
    #[test]
    #[ignore]
    fn real_server_formats_a_file() {
        let root = std::env::temp_dir().join(format!("side-lsp-fmt-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("main.c");
        let text = "int main(void){return 0;}\n";
        std::fs::write(&file, text).unwrap();
        let binary = locate("clangd").expect("clangd instalado");
        let config = super::super::config::Config::merged(None);
        let client = Client::start(config.server_for("c").unwrap(), &binary, &root).unwrap();
        let uri = path_to_uri(&file);
        client.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "c", "version": 1, "text": text } }),
        );
        let reply = block_on(client.request(
            "textDocument/formatting",
            json!({ "textDocument": { "uri": uri }, "options": { "tabSize": 2, "insertSpaces": true } }),
        ))
        .unwrap();
        let edits: Vec<lsp_types::TextEdit> = serde_json::from_value(reply).unwrap();
        let formatted = crate::format::apply_edits(text, edits);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(formatted, "int main(void) { return 0; }\n");
    }

    /// TypeScript: diagnósticos publicados y autocompletado con importación automática.
    /// `cargo test real_typescript -- --ignored` (requiere typescript-language-server).
    #[test]
    #[ignore]
    fn real_typescript_offers_auto_imports_and_diagnostics() {
        let root = std::env::temp_dir().join(format!("side-lsp-ts-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("tsconfig.json"), r#"{"compilerOptions":{"strict":true}}"#).unwrap();
        std::fs::write(root.join("util.ts"), "export function duplicar(x: number) { return x * 2; }\n")
            .unwrap();
        let file = root.join("main.ts");
        let text = "const n: number = 'texto';\nduplic";
        std::fs::write(&file, text).unwrap();

        let binary = locate("typescript-language-server").expect("typescript-language-server");
        let config = super::super::config::Config::merged(None);
        let (server, binary) =
            super::super::with_fallbacks(config.server_for("typescript").unwrap(), &binary, &root);
        let client = Client::start(&server, &binary, &root).unwrap();
        let uri = path_to_uri(&file);
        let (sender, diagnostics) = async_channel::unbounded();
        client.listen(&uri, sender);
        client.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "typescript", "version": 1, "text": text } }),
        );
        client.pull_diagnostics(&uri);

        let position = super::super::convert::offset_to_lsp(text, text.len());
        let reply = block_on(client.request(
            "textDocument/completion",
            json!({ "textDocument": { "uri": uri }, "position": position,
                    "context": { "triggerKind": 1 } }),
        ))
        .unwrap();
        let items = reply.get("items").cloned().unwrap_or(reply);
        let item = items
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["label"] == "duplicar")
            .cloned()
            .expect("sugiere duplicar");
        let resolved = block_on(client.request("completionItem/resolve", item)).unwrap();
        let edits = resolved["additionalTextEdits"].to_string();
        assert!(edits.contains("import") && edits.contains("./util"), "{resolved}");

        let (_, published) = block_on(async {
            loop {
                let (server, list) = diagnostics.recv().await.unwrap();
                if list.as_array().is_some_and(|list| !list.is_empty()) {
                    return (server, list);
                }
            }
        });
        assert!(published.to_string().contains("number"), "{published}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// rust-analyzer sobre este mismo proyecto: `cargo test real_rust -- --ignored`.
    /// Tarda: espera a que termine de indexar.
    #[test]
    #[ignore]
    fn real_rust_analyzer_finds_a_definition() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let binary = locate("rust-analyzer").expect("rust-analyzer");
        let config = super::super::config::Config::merged(None);
        let client = Client::start(config.server_for("rust").unwrap(), &binary, root).unwrap();
        let file = root.join("src/lsp/client.rs");
        let text = std::fs::read_to_string(&file).unwrap();
        let uri = path_to_uri(&file);
        client.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "rust", "version": 1, "text": text } }),
        );
        let offset = text.find("path_to_uri(root)").unwrap() + 2;
        let position = super::super::convert::offset_to_lsp(&text, offset);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
        loop {
            let reply = block_on(client.request(
                "textDocument/definition",
                json!({ "textDocument": { "uri": uri }, "position": position }),
            ));
            if let Ok(reply) = &reply
                && reply.to_string().contains("convert.rs")
            {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "sin definición: {reply:?}");
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    }

    /// Cada servidor conocido que esté instalado arranca y termina el saludo:
    /// `cargo test real_every -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_every_installed_server_initializes() {
        let root = std::env::temp_dir().join(format!("side-lsp-all-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("package.json"), "{}").unwrap();
        let config = super::super::config::Config::merged(None);
        let mut failed = Vec::new();
        for server in &config.servers {
            let Some(binary) = locate(&server.command) else {
                eprintln!("{:<10} no instalado", server.name);
                continue;
            };
            let (server, binary) = super::super::with_fallbacks(server, &binary, &root);
            let client = Client::start(&server, &binary, &root).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while client.capabilities.lock().unwrap().is_none()
                && client.is_alive()
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let ready = client.capabilities.lock().unwrap().is_some() && client.is_alive();
            eprintln!("{:<10} {} ({})", server.name, if ready { "listo" } else { "FALLÓ" }, binary.display());
            if !ready {
                failed.push(server.name.clone());
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
        assert!(failed.is_empty(), "no arrancaron: {failed:?}");
    }

    #[test]
    fn configuration_requests_get_one_answer_per_item() {
        let params = json!({ "items": [{ "section": "a" }, { "section": "b" }] });
        assert_eq!(
            answer_server_request("workspace/configuration", Some(&params)),
            json!([null, null])
        );
        assert_eq!(answer_server_request("client/registerCapability", None), Value::Null);
    }
}
