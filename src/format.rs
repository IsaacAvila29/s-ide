//! Dar formato a un archivo (⇧⌥F, o al guardar si está activado).
//!
//! Cada lenguaje usa su formateador externo si lo tiene configurado (Prettier para la web,
//! Ruff para Python...); si no, el de su servidor de lenguaje (rust-analyzer usa rustfmt,
//! gopls gofmt, clangd clang-format). Los formateadores externos se configuran en
//! `~/.config/s-ide/lsp.json`, sección `formatters` (ver `lsp::config`).

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use lsp_types::TextEdit;

use crate::lsp::{self, config::Config};

/// Un formateador que lee el archivo por stdin y lo escribe formateado por stdout.
#[derive(Debug, PartialEq)]
pub struct External {
    pub name: String,
    pub binary: PathBuf,
    pub args: Vec<String>,
    /// Carpeta del archivo: así el formateador encuentra la configuración del proyecto
    /// (`.prettierrc`, `pyproject.toml`...).
    pub cwd: PathBuf,
}

const TIMEOUT: Duration = Duration::from_secs(20);

/// Busca primero en los `node_modules/.bin` del proyecto, desde la carpeta del archivo
/// hacia arriba sin salir del worktree, para usar la versión que fija el proyecto.
fn locate(command: &str, file: &Path, worktree: Option<&Path>) -> Option<PathBuf> {
    if !command.contains('/')
        && let (Some(dir), Some(worktree)) = (file.parent(), worktree)
    {
        let local = dir
            .ancestors()
            .take_while(|dir| dir.starts_with(worktree))
            .map(|dir| dir.join("node_modules/.bin").join(command))
            .find(|path| path.is_file());
        if local.is_some() {
            return local;
        }
    }
    lsp::locate(command)
}

/// El formateador externo de un archivo, si su lenguaje tiene uno instalado.
pub fn external_for(path: &Path, worktree: Option<&Path>) -> Option<External> {
    let config = Config::load();
    let language = config.language_of(path)?;
    let file = path.to_string_lossy();
    config.formatters_for(&language).into_iter().find_map(|formatter| {
        let binary = locate(&formatter.command, path, worktree)?;
        Some(External {
            name: formatter.name.clone(),
            binary,
            args: formatter.args.iter().map(|arg| arg.replace("{file}", &file)).collect(),
            cwd: path.parent().unwrap_or(path).to_path_buf(),
        })
    })
}

impl External {
    /// Ejecuta el formateador con el texto. Si falla, el error lleva lo que escribió.
    pub fn run(&self, text: &str) -> Result<String> {
        let mut child = Command::new(&self.binary)
            .args(&self.args)
            .current_dir(&self.cwd)
            .env("PATH", lsp::server_path(&self.binary))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("no se pudo ejecutar {}", self.name))?;

        // Escribir y leer a la vez: con archivos grandes, el formateador llena su salida
        // antes de terminar de leer la entrada.
        let mut stdin = child.stdin.take().context("sin entrada")?;
        let input = text.to_string();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let mut stdout = child.stdout.take().context("sin salida")?;
        let reader = std::thread::spawn(move || {
            let mut out = String::new();
            stdout.read_to_string(&mut out).map(|_| out)
        });
        let mut stderr = child.stderr.take().context("sin salida de errores")?;
        let errors = std::thread::spawn(move || {
            let mut out = String::new();
            let _ = stderr.read_to_string(&mut out);
            out
        });

        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if started.elapsed() > TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                bail!("{} tardó demasiado", self.name);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let _ = writer.join();
        let output = reader.join().map_err(|_| anyhow::anyhow!("{} falló", self.name))??;
        let errors = errors.join().unwrap_or_default();
        if !status.success() {
            let detail: Vec<&str> = errors.lines().filter(|line| !line.trim().is_empty()).take(3).collect();
            bail!("{} no pudo dar formato: {}", self.name, detail.join(" · "));
        }
        Ok(output)
    }
}

/// Aplica las ediciones de un servidor (columnas UTF-16) al texto.
pub fn apply_edits(text: &str, edits: Vec<TextEdit>) -> String {
    let mut edits: Vec<(usize, usize, String)> = edits
        .into_iter()
        .map(|edit| {
            let start = lsp::lsp_to_offset(text, edit.range.start);
            let end = lsp::lsp_to_offset(text, edit.range.end).max(start);
            (start, end, edit.new_text)
        })
        .collect();
    // De atrás hacia delante, para que cada edición no mueva las siguientes.
    edits.sort_by_key(|(start, end, _)| std::cmp::Reverse((*start, *end)));
    let mut out = text.to_string();
    let mut limit = usize::MAX;
    for (start, end, new_text) in edits {
        if end > limit {
            continue; // se solapa con una ya aplicada
        }
        out.replace_range(start..end, &new_text);
        limit = start;
    }
    out
}

/// Sangría del archivo para el servidor: tabuladores si alguna línea empieza con uno; si
/// no, el menor número de espacios con que empieza una línea sangrada (4 si no hay).
pub fn indentation(text: &str) -> (u32, bool) {
    if text.lines().any(|line| line.starts_with('\t')) {
        return (4, false);
    }
    let size = text
        .lines()
        .filter(|line| line.starts_with(' ') && !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(4)
        .clamp(1, 8);
    (size as u32, true)
}

static ON_SAVE: AtomicBool = AtomicBool::new(true);

fn store() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config").join("s-ide").join("format-on-save"))
}

/// Lee la preferencia guardada (activado por defecto, como `editor.formatOnSave` en un
/// proyecto con Prettier; se desactiva desde el menú Archivo o la paleta).
pub fn load() {
    let saved = store().and_then(|path| std::fs::read_to_string(path).ok());
    ON_SAVE.store(saved.as_deref().map(str::trim) != Some("off"), Ordering::Relaxed);
}

pub fn on_save() -> bool {
    ON_SAVE.load(Ordering::Relaxed)
}

pub fn toggle_on_save() {
    let enabled = !on_save();
    ON_SAVE.store(enabled, Ordering::Relaxed);
    if let Some(store) = store() {
        if let Some(parent) = store.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(store, if enabled { "on" } else { "off" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{Position, Range};

    fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> TextEdit {
        TextEdit::new(
            Range::new(Position::new(start.0, start.1), Position::new(end.0, end.1)),
            text.into(),
        )
    }

    #[test]
    fn server_edits_apply_back_to_front() {
        let text = "fn  main(){\nlet x=1;\n}\n";
        let edits = vec![
            edit((0, 2), (0, 4), " "),
            edit((0, 10), (0, 10), " "),
            edit((1, 0), (1, 0), "    "),
            edit((1, 5), (1, 6), " = "),
        ];
        assert_eq!(apply_edits(text, edits), "fn main() {\n    let x = 1;\n}\n");
    }

    #[test]
    fn detects_the_indentation() {
        assert_eq!(indentation("a\n  b\n    c\n"), (2, true));
        assert_eq!(indentation("a\n\tb\n"), (4, false));
        assert_eq!(indentation("sin sangría"), (4, true));
    }

    #[test]
    fn prettier_and_ruff_are_the_defaults() {
        let config = Config::merged(None);
        let names = |language: &str| -> Vec<String> {
            config.formatters_for(language).into_iter().map(|f| f.name.clone()).collect()
        };
        for language in ["typescriptreact", "javascript", "css", "json", "markdown", "yaml"] {
            assert_eq!(names(language), ["prettier"], "{language}");
        }
        assert_eq!(names("python"), ["ruff"]);
        // Rust, Go y C usan el formateador de su servidor.
        assert!(names("rust").is_empty());
    }

    /// Prettier de verdad: `cargo test real_prettier -- --ignored`.
    #[test]
    #[ignore]
    fn real_prettier_formats_tsx() {
        let dir = std::env::temp_dir().join(format!("side-format-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("App.tsx");
        let formatter = external_for(&file, Some(&dir)).expect("prettier instalado");
        let out = formatter.run("const App=()=><div className='a'>{1+1}</div>\n").unwrap();
        assert_eq!(out, "const App = () => <div className=\"a\">{1 + 1}</div>;\n");
        let error = formatter.run("const = ;").unwrap_err().to_string();
        assert!(error.contains("prettier"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Ruff de verdad: `cargo test real_ruff -- --ignored`.
    #[test]
    #[ignore]
    fn real_ruff_formats_python() {
        let dir = std::env::temp_dir().join(format!("side-ruff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let formatter = external_for(&dir.join("main.py"), Some(&dir)).expect("ruff instalado");
        assert_eq!(formatter.run("x=[1,2 ,3]\n").unwrap(), "x = [1, 2, 3]\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
