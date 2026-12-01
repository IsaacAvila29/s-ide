//! Qué servidor de lenguaje atiende cada archivo.
//!
//! Hay una lista de servidores conocidos (Rust, TypeScript/React/Nest, Python, Go...) y el
//! usuario puede cambiarla o ampliarla en `~/.config/s-ide/lsp.json`:
//!
//! ```json
//! {
//!   "servers": {
//!     "typescript": { "command": "/ruta/a/typescript-language-server" },
//!     "python": { "enabled": false },
//!     "vue": {
//!       "command": "vue-language-server",
//!       "args": ["--stdio"],
//!       "languages": ["vue"],
//!       "root_markers": ["package.json"],
//!       "initialization_options": { "typescript": { "tsdk": "node_modules/typescript/lib" } }
//!     }
//!   },
//!   "extensions": { "mdx": "mdx" }
//! }
//! ```
//!
//! Un servidor con el nombre de uno conocido solo cambia los campos que trae; uno nuevo se
//! añade; `"enabled": false` lo desactiva. `extensions` asocia extensiones de archivo a
//! identificadores de lenguaje LSP.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    /// Identificadores de lenguaje LSP que atiende (`typescriptreact`, `rust`...).
    pub languages: Vec<String>,
    /// Archivos que marcan la raíz del proyecto (`Cargo.toml`, `package.json`...).
    pub root_markers: Vec<String>,
    pub initialization_options: Option<Value>,
}

/// Formateador externo: lee el archivo por stdin y lo devuelve formateado por stdout.
/// En `args`, `{file}` se cambia por la ruta del archivo.
#[derive(Clone, Debug, PartialEq)]
pub struct Formatter {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub servers: Vec<Server>,
    pub formatters: Vec<Formatter>,
    extensions: HashMap<String, String>,
}

/// Formateadores conocidos; los lenguajes que no tienen uno usan el de su servidor.
fn default_formatters() -> Vec<Formatter> {
    let strings = |items: &[&str]| items.iter().map(|item| item.to_string()).collect();
    vec![
        Formatter {
            name: "prettier".into(),
            command: "prettier".into(),
            args: strings(&["--stdin-filepath", "{file}"]),
            languages: strings(&[
                "javascript", "javascriptreact", "typescript", "typescriptreact", "css", "scss",
                "less", "html", "vue", "json", "jsonc", "yaml", "markdown", "graphql",
            ]),
        },
        Formatter {
            name: "ruff".into(),
            command: "ruff".into(),
            args: strings(&["format", "--stdin-filename", "{file}", "-"]),
            languages: strings(&["python"]),
        },
    ]
}

fn server(name: &str, command: &str, args: &[&str], languages: &[&str], markers: &[&str]) -> Server {
    let strings = |items: &[&str]| items.iter().map(|item| item.to_string()).collect();
    Server {
        name: name.into(),
        command: command.into(),
        args: strings(args),
        languages: strings(languages),
        root_markers: strings(markers),
        initialization_options: None,
    }
}

/// Servidores conocidos. Solo se arrancan si su ejecutable está instalado.
fn default_servers() -> Vec<Server> {
    let js = ["typescript", "typescriptreact", "javascript", "javascriptreact"];
    vec![
        server("rust", "rust-analyzer", &[], &["rust"], &["Cargo.toml"]),
        // React (JSX/TSX), Nest, Next, Express...: todo pasa por el servidor de TypeScript.
        server(
            "typescript",
            "typescript-language-server",
            &["--stdio"],
            &js,
            &["tsconfig.json", "jsconfig.json", "package.json"],
        ),
        server(
            "python",
            "pyright-langserver",
            &["--stdio"],
            &["python"],
            &["pyproject.toml", "setup.py", "requirements.txt"],
        ),
        server("go", "gopls", &[], &["go"], &["go.mod"]),
        server("c", "clangd", &[], &["c", "cpp"], &["compile_commands.json", ".clangd"]),
        server("css", "vscode-css-language-server", &["--stdio"], &["css", "scss", "less"], &[]),
        server("html", "vscode-html-language-server", &["--stdio"], &["html"], &[]),
        server("json", "vscode-json-language-server", &["--stdio"], &["json", "jsonc"], &[]),
        server("svelte", "svelteserver", &["--stdio"], &["svelte"], &["package.json"]),
        server("yaml", "yaml-language-server", &["--stdio"], &["yaml"], &[]),
        server("bash", "bash-language-server", &["start"], &["shellscript"], &[]),
        // Acompaña a los anteriores: clases de Tailwind en HTML, CSS, JSX, Svelte, Vue...
        server(
            "tailwind",
            "tailwindcss-language-server",
            &["--stdio"],
            &[
                "html", "css", "scss", "javascriptreact", "typescriptreact", "svelte", "vue",
                "astro",
            ],
            &["package.json"],
        ),
    ]
}

/// Identificador de lenguaje LSP por extensión de archivo.
fn default_language(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "py" | "pyi" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "css" => "css",
        "scss" => "scss",
        "less" => "less",
        "html" | "htm" => "html",
        "json" => "json",
        "jsonc" => "jsonc",
        "svelte" => "svelte",
        "vue" => "vue",
        "astro" => "astro",
        "yaml" | "yml" => "yaml",
        "sh" | "bash" | "zsh" => "shellscript",
        "toml" => "toml",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "rb" => "ruby",
        "php" => "php",
        "lua" => "lua",
        "graphql" | "gql" => "graphql",
        "md" | "markdown" | "mdx" => "markdown",
        _ => return None,
    })
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect()
    })
}

impl Config {
    /// Los servidores conocidos con los cambios del archivo del usuario, si lo hay.
    pub fn load() -> Self {
        let user = user_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<Value>(&strip_comments(&text)).ok());
        Self::merged(user.as_ref())
    }

    pub fn merged(user: Option<&Value>) -> Self {
        let mut servers = default_servers();
        let mut formatters = default_formatters();
        let mut extensions = HashMap::new();
        let Some(user) = user else { return Self { servers, formatters, extensions } };

        if let Some(entries) = user.get("servers").and_then(Value::as_object) {
            for (name, entry) in entries {
                let index = match servers.iter().position(|server| &server.name == name) {
                    Some(index) => index,
                    None => {
                        servers.push(server(name, name, &[], &[], &[]));
                        servers.len() - 1
                    }
                };
                if entry.get("enabled").and_then(Value::as_bool) == Some(false) {
                    servers.remove(index);
                    continue;
                }
                let server = &mut servers[index];
                if let Some(command) = entry.get("command").and_then(Value::as_str) {
                    server.command = command.to_string();
                }
                if let Some(args) = entry.get("args").and_then(strings) {
                    server.args = args;
                }
                if let Some(languages) = entry.get("languages").and_then(strings) {
                    server.languages = languages;
                }
                if let Some(markers) = entry.get("root_markers").and_then(strings) {
                    server.root_markers = markers;
                }
                if let Some(options) = entry.get("initialization_options") {
                    server.initialization_options = Some(options.clone());
                }
            }
        }
        if let Some(entries) = user.get("formatters").and_then(Value::as_object) {
            for (name, entry) in entries {
                let index = match formatters.iter().position(|formatter| &formatter.name == name) {
                    Some(index) => index,
                    None => {
                        formatters.push(Formatter {
                            name: name.clone(),
                            command: name.clone(),
                            args: Vec::new(),
                            languages: Vec::new(),
                        });
                        formatters.len() - 1
                    }
                };
                if entry.get("enabled").and_then(Value::as_bool) == Some(false) {
                    formatters.remove(index);
                    continue;
                }
                let formatter = &mut formatters[index];
                if let Some(command) = entry.get("command").and_then(Value::as_str) {
                    formatter.command = command.to_string();
                }
                if let Some(args) = entry.get("args").and_then(strings) {
                    formatter.args = args;
                }
                if let Some(languages) = entry.get("languages").and_then(strings) {
                    formatter.languages = languages;
                }
            }
        }
        if let Some(entries) = user.get("extensions").and_then(Value::as_object) {
            for (extension, language) in entries {
                if let Some(language) = language.as_str() {
                    extensions.insert(extension.trim_start_matches('.').to_lowercase(), language.into());
                }
            }
        }
        Self { servers, formatters, extensions }
    }

    /// Formateadores externos de un lenguaje, en orden de preferencia.
    pub fn formatters_for(&self, language: &str) -> Vec<&Formatter> {
        self.formatters.iter().filter(|f| f.languages.iter().any(|l| l == language)).collect()
    }

    /// Identificador de lenguaje LSP de un archivo.
    pub fn language_of(&self, path: &Path) -> Option<String> {
        let extension = path.extension()?.to_str()?.to_lowercase();
        self.extensions
            .get(&extension)
            .cloned()
            .or_else(|| default_language(&extension).map(str::to_string))
    }

    /// Servidores de un lenguaje, en orden: el primero es el principal (definiciones,
    /// ayuda); el autocompletado y los diagnósticos se juntan de todos.
    pub fn servers_for(&self, language: &str) -> Vec<&Server> {
        self.servers.iter().filter(|server| server.languages.iter().any(|l| l == language)).collect()
    }

    #[cfg(test)]
    pub fn server_for(&self, language: &str) -> Option<&Server> {
        self.servers_for(language).into_iter().next()
    }
}

/// Raíz del proyecto para un archivo: la carpeta más externa con alguno de los marcadores,
/// sin salir del worktree. Así un monorepo o un workspace de Cargo usan un solo servidor.
pub fn project_root(file: &Path, worktree: &Path, markers: &[String]) -> PathBuf {
    let Some(dir) = file.parent() else { return worktree.to_path_buf() };
    dir.ancestors()
        .take_while(|dir| dir.starts_with(worktree))
        .filter(|dir| markers.iter().any(|marker| dir.join(marker).exists()))
        .last()
        .unwrap_or(worktree)
        .to_path_buf()
}

pub fn user_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config").join("s-ide").join("lsp.json"))
}

/// Plantilla que se crea la primera vez que se abre la configuración.
pub const TEMPLATE: &str = r#"{
  // Servidores de lenguaje de S-IDE. Los cambios se aplican al abrir de nuevo S-IDE.
  //
  // Servidores conocidos (se usan si están instalados): rust, typescript (TS, JS, React,
  // Nest...), python, go, c, css, html, json, svelte, yaml, bash y tailwind. Aquí puedes
  // cambiar su comando, desactivarlos o añadir otros. Si varios atienden el mismo lenguaje
  // (typescript y tailwind en .tsx), se usan todos: el primero da las definiciones.
  //
  // Instalación de los más comunes:
  //   npm i -g typescript typescript-language-server     (TypeScript, React, Nest)
  //   npm i -g pyright                                  (Python)
  //   npm i -g vscode-langservers-extracted             (CSS, HTML, JSON)
  //   npm i -g @tailwindcss/language-server             (Tailwind)
  //   rustup component add rust-analyzer                (Rust)
  //   brew install gopls                                (Go)
  "servers": {
    // "python": { "enabled": false },
    // "vue": {
    //   "command": "vue-language-server",
    //   "args": ["--stdio"],
    //   "languages": ["vue"],
    //   "root_markers": ["package.json"],
    //   "initialization_options": { "typescript": { "tsdk": "node_modules/typescript/lib" } }
    // }
  },
  // Formateadores (⇧⌥F, o al guardar: "Activar o desactivar el formato al guardar" en la
  // paleta). Conocidos: prettier (web, JSON, YAML, Markdown) y ruff (Python). Se usa el
  // del proyecto (node_modules/.bin) si lo hay. Los lenguajes sin formateador usan el de su
  // servidor (rustfmt en Rust, gofmt en Go, clang-format en C). `{file}` es la ruta.
  "formatters": {
    // "prettier": { "enabled": false },
    // "black": { "command": "black", "args": ["--quiet", "-"], "languages": ["python"] }
  },
  // Extensiones extra y su lenguaje LSP, por ejemplo: "mdx": "mdx"
  "extensions": {}
}
"#;

/// Quita los comentarios `//` (fuera de cadenas) para que la plantilla siga siendo JSON.
pub fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut in_string = false;
        let mut escaped = false;
        let mut cut = line.len();
        let bytes = line.as_bytes();
        for (index, &byte) in bytes.iter().enumerate() {
            match byte {
                _ if escaped => escaped = false,
                b'\\' if in_string => escaped = true,
                b'"' => in_string = !in_string,
                b'/' if !in_string && bytes.get(index + 1) == Some(&b'/') => {
                    cut = index;
                    break;
                }
                _ => {}
            }
        }
        out.push_str(&line[..cut]);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn react_and_nest_files_go_to_the_typescript_server() {
        let config = Config::merged(None);
        for file in ["App.tsx", "app.module.ts", "index.jsx", "main.js"] {
            let language = config.language_of(Path::new(file)).unwrap();
            assert_eq!(config.server_for(&language).unwrap().name, "typescript", "{file}");
        }
        // En JSX y TSX, Tailwind acompaña a TypeScript.
        for file in ["App.tsx", "index.jsx"] {
            let language = config.language_of(Path::new(file)).unwrap();
            let names: Vec<&str> =
                config.servers_for(&language).iter().map(|s| s.name.as_str()).collect();
            assert_eq!(names, ["typescript", "tailwind"], "{file}");
        }
        assert_eq!(config.language_of(Path::new("Main.RS")).as_deref(), Some("rust"));
        assert_eq!(config.language_of(Path::new("README")), None);
    }

    #[test]
    fn user_file_overrides_adds_and_disables_servers() {
        let user = json!({
            "servers": {
                "rust": { "command": "/opt/ra" },
                "python": { "enabled": false },
                "vue": { "command": "vue-language-server", "args": ["--stdio"], "languages": ["vue"] }
            },
            "extensions": { ".MDX": "mdx" }
        });
        let config = Config::merged(Some(&user));
        let rust = config.server_for("rust").unwrap();
        assert_eq!(rust.command, "/opt/ra");
        assert_eq!(rust.root_markers, ["Cargo.toml"]);
        assert!(config.server_for("python").is_none());
        assert_eq!(config.server_for("vue").unwrap().args, ["--stdio"]);
        assert_eq!(config.language_of(Path::new("doc.mdx")).as_deref(), Some("mdx"));
    }

    #[test]
    fn template_is_valid_json_once_comments_are_removed() {
        let value: Value = serde_json::from_str(&strip_comments(TEMPLATE)).unwrap();
        assert!(value.get("servers").is_some());
        assert_eq!(strip_comments(r#"{"a": "http://x"} // nota"#).trim(), r#"{"a": "http://x"}"#);
    }

    #[test]
    fn project_root_is_the_outermost_marker_inside_the_worktree() {
        let base = std::env::temp_dir().join(format!("side-lsp-root-{}", std::process::id()));
        let app = base.join("apps/web/src");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(base.join("apps/web/package.json"), "{}").unwrap();
        let file = app.join("App.tsx");
        let markers = vec!["package.json".to_string()];
        assert_eq!(project_root(&file, &base, &markers), base.join("apps/web"));
        std::fs::write(base.join("package.json"), "{}").unwrap();
        assert_eq!(project_root(&file, &base, &markers), base);
        assert_eq!(project_root(&file, &base, &[]), base);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
