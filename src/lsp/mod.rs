//! Servidores de lenguaje (LSP): ir a la definición (Cmd+clic, F12), autocompletado y
//! ayuda al pasar el ratón, para cualquier lenguaje que tenga servidor instalado.
//!
//! Un servidor por lenguaje y raíz de proyecto, compartido por todas las pestañas y
//! ventanas; se arranca la primera vez que se abre un archivo suyo y vive mientras la app.

mod client;
pub mod config;
mod convert;
mod provider;
mod snippet;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use serde_json::json;

pub use convert::uri_to_path;
pub use client::{locate, server_path};
pub use convert::{lsp_to_offset, range_to_editor};
pub use provider::{CodeCompletion, Navigation, PendingCursor};

use client::Client;
use config::Config;

#[derive(Default)]
struct Registry {
    clients: HashMap<(String, PathBuf), Arc<Client>>,
    /// Servidores que no se encontraron o no arrancaron: no se reintenta en cada archivo.
    unavailable: HashSet<String>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

/// Servidor para un archivo, arrancándolo si hace falta. Un archivo fuera del proyecto
/// (una dependencia a la que se llegó con "ir a la definición") usa el servidor que ya
/// esté abierto para su lenguaje.
fn client_for(server: &config::Server, file: &Path, worktree: Option<&Path>) -> Option<Arc<Client>> {
    let mut registry = REGISTRY.lock().ok()?;
    let registry = registry.get_or_insert_with(Registry::default);
    // Un servidor que se cerró (o que arranca y muere, como el proxy de rustup sin el
    // componente instalado) no se vuelve a lanzar en cada archivo.
    let unavailable = &mut registry.unavailable;
    registry.clients.retain(|(_, _), client| {
        if !client.is_alive() {
            unavailable.insert(client.command.clone());
        }
        client.is_alive()
    });

    let Some(worktree) = worktree.filter(|worktree| file.starts_with(worktree)) else {
        return registry
            .clients
            .iter()
            .find(|((name, root), _)| *name == server.name && file.starts_with(root))
            .or_else(|| registry.clients.iter().find(|((name, _), _)| *name == server.name))
            .map(|(_, client)| client.clone());
    };

    let root = config::project_root(file, worktree, &server.root_markers);
    let key = (server.name.clone(), root.clone());
    if let Some(client) = registry.clients.get(&key) {
        return Some(client.clone());
    }
    if registry.unavailable.contains(&server.command) {
        return None;
    }
    let started = client::locate(&server.command)
        .ok_or_else(|| anyhow::anyhow!("no está instalado"))
        .and_then(|binary| {
            let (server, binary) = with_fallbacks(server, &binary, &root);
            Client::start(&server, &binary, &root)
        });
    match started {
        Ok(client) => {
            registry.clients.insert(key, client.clone());
            Some(client)
        }
        Err(_) => {
            registry.unavailable.insert(server.command.clone());
            None
        }
    }
}

/// Versión principal del paquete `typescript` instalado en una carpeta `node_modules`.
fn typescript_major(modules: &Path) -> Option<u32> {
    let manifest = std::fs::read_to_string(modules.join("typescript/package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
    manifest.get("version")?.as_str()?.split('.').next()?.parse().ok()
}

/// Ajustes para que un servidor arranque con lo que haya instalado.
///
/// TypeScript tiene dos servidores: hasta la versión 6, `typescript-language-server` sobre
/// el `tsserver.js` del paquete; desde la 7 (el compilador nativo), el propio
/// `tsc --lsp --stdio`. Se usa la versión del proyecto y, si no trae, la global.
fn with_fallbacks(server: &config::Server, binary: &Path, root: &Path) -> (config::Server, PathBuf) {
    let mut server = server.clone();
    let mut binary = binary.to_path_buf();
    let customized = server
        .initialization_options
        .as_ref()
        .is_some_and(|options| options.pointer("/tsserver/path").is_some());
    if !server.command.ends_with("typescript-language-server") || customized {
        return (server, binary);
    }

    let native = |tsc: PathBuf, server: &mut config::Server| {
        server.args = vec!["--lsp".into(), "--stdio".into()];
        tsc
    };
    let project = root.join("node_modules");
    if project.join("typescript/lib/tsserver.js").exists() {
        return (server, binary);
    }
    if typescript_major(&project).is_some_and(|major| major >= 7) {
        let tsc = project.join(".bin/tsc");
        if tsc.exists() {
            binary = native(tsc, &mut server);
            return (server, binary);
        }
    }

    // Global: el `typescript` instalado junto a typescript-language-server.
    let global = std::fs::canonicalize(&binary)
        .ok()
        .and_then(|real| real.ancestors().find(|dir| dir.ends_with("node_modules")).map(Path::to_path_buf));
    if let Some(global) = global {
        let tsserver = global.join("typescript/lib/tsserver.js");
        if tsserver.exists() {
            let mut options = server.initialization_options.take().unwrap_or_else(|| json!({}));
            if let Some(object) = options.as_object_mut() {
                object.insert("tsserver".into(), json!({ "path": tsserver }));
            }
            server.initialization_options = Some(options);
        } else if typescript_major(&global).is_some_and(|major| major >= 7)
            && let Some(tsc) = client::locate("tsc")
        {
            binary = native(tsc, &mut server);
        }
    }
    (server, binary)
}

/// Un archivo abierto en sus servidores (normalmente uno; dos en un `.tsx` con Tailwind).
/// Al soltarse, los servidores lo dan por cerrado.
pub struct Document {
    /// El primero es el principal: definiciones y ayuda al pasar el ratón.
    clients: Vec<Arc<Client>>,
    uri: String,
    path: PathBuf,
    version: Cell<i32>,
    /// Huella del último texto enviado, para no reenviarlo si no cambió.
    sent: Cell<u64>,
    diagnostics: async_channel::Receiver<(String, serde_json::Value)>,
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Document {
    /// Abre el archivo en sus servidores; `None` si su lenguaje no tiene ninguno disponible.
    /// `worktree` es la carpeta del proyecto, o `None` si el archivo está fuera de ella.
    pub fn open(path: &Path, worktree: Option<&Path>, text: &str) -> Option<Self> {
        let config = Config::load();
        let language = config.language_of(path)?;
        let clients: Vec<Arc<Client>> = config
            .servers_for(&language)
            .into_iter()
            .filter_map(|server| client_for(server, path, worktree))
            .collect();
        if clients.is_empty() {
            return None;
        }
        let uri = convert::path_to_uri(path);
        let (sender, diagnostics) = async_channel::unbounded();
        for client in &clients {
            client.listen(&uri, sender.clone());
            client.notify(
                "textDocument/didOpen",
                json!({ "textDocument": {
                    "uri": uri, "languageId": language, "version": 1, "text": text
                }}),
            );
            client.pull_diagnostics(&uri);
        }
        Some(Self {
            clients,
            uri,
            path: path.to_path_buf(),
            version: Cell::new(1),
            sent: Cell::new(fingerprint(text)),
            diagnostics,
        })
    }

    /// Diagnósticos según los van publicando los servidores: (servidor, lista LSP).
    pub fn diagnostics(&self) -> async_channel::Receiver<(String, serde_json::Value)> {
        self.diagnostics.clone()
    }

    /// El primer servidor que anuncia una capacidad (`/definitionProvider`...).
    fn client_with(&self, capability: &str) -> Option<&Arc<Client>> {
        self.clients.iter().find(|client| client.supports(capability))
    }

    /// Envía el texto actual si cambió desde la última vez (sincronización completa).
    pub fn sync(&self, text: &str) {
        let print = fingerprint(text);
        if print == self.sent.get() {
            return;
        }
        self.sent.set(print);
        self.version.set(self.version.get() + 1);
        let params = json!({
            "textDocument": { "uri": self.uri, "version": self.version.get() },
            "contentChanges": [{ "text": text }]
        });
        for client in &self.clients {
            client.notify("textDocument/didChange", params.clone());
            client.pull_diagnostics(&self.uri);
        }
    }

    /// Pide al servidor que dé formato al archivo entero; `None` si ninguno lo ofrece.
    pub fn format(
        &self,
        text: &str,
    ) -> Option<impl std::future::Future<Output = anyhow::Result<serde_json::Value>> + Send + 'static>
    {
        let client = self.client_with("/documentFormattingProvider")?;
        self.sync(text);
        let (tab_size, insert_spaces) = crate::format::indentation(text);
        Some(client.request(
            "textDocument/formatting",
            json!({
                "textDocument": { "uri": self.uri },
                "options": { "tabSize": tab_size, "insertSpaces": insert_spaces },
            }),
        ))
    }

    pub fn saved(&self, text: &str) {
        self.sync(text);
        for client in &self.clients {
            client.notify("textDocument/didSave", json!({ "textDocument": { "uri": self.uri } }));
        }
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        for client in &self.clients {
            client.unlisten(&self.uri);
            client.notify("textDocument/didClose", json!({ "textDocument": { "uri": self.uri } }));
        }
    }
}

/// Ruta de la configuración del usuario, creándola con la plantilla si aún no existe.
pub fn ensure_user_config() -> anyhow::Result<PathBuf> {
    let path = config::user_file().ok_or_else(|| anyhow::anyhow!("no encuentro la carpeta HOME"))?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, config::TEMPLATE)?;
    }
    Ok(path)
}
