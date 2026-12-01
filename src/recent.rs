//! Proyectos abiertos recientemente, guardados en `~/.config/s-ide/recent`.

use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 20;

fn store() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config").join("s-ide").join("recent"))
}

/// Proyectos recientes que siguen existiendo, del más reciente al más antiguo.
pub fn load() -> Vec<PathBuf> {
    let Some(text) = store().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Vec::new();
    };
    parse(&text).into_iter().filter(|path| path.is_dir()).collect()
}

/// Apunta `project` como el más reciente.
pub fn remember(project: &Path) {
    let Some(store) = store() else { return };
    let previous = std::fs::read_to_string(&store).unwrap_or_default();
    if let Some(parent) = store.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&store, with_project(&previous, project));
}

fn parse(text: &str) -> Vec<PathBuf> {
    text.lines().filter(|line| !line.trim().is_empty()).map(PathBuf::from).collect()
}

fn with_project(previous: &str, project: &Path) -> String {
    let mut projects = vec![project.to_path_buf()];
    projects.extend(parse(previous).into_iter().filter(|path| path != project));
    projects.truncate(MAX_RECENT);
    let lines: Vec<String> = projects.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    lines.join("\n") + "\n"
}

/// Ruta con `~` en lugar de la carpeta personal, para mostrar.
pub fn display(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(home) if text.starts_with(&home) => format!("~{}", &text[home.len()..]),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_goes_first_without_duplicates() {
        let stored = with_project("/a\n/b\n", Path::new("/b"));
        assert_eq!(stored, "/b\n/a\n");
        let stored = with_project(&stored, Path::new("/c"));
        assert_eq!(parse(&stored), [Path::new("/c"), Path::new("/b"), Path::new("/a")]);
    }

    #[test]
    fn keeps_a_bounded_history() {
        let mut stored = String::new();
        for index in 0..MAX_RECENT + 5 {
            stored = with_project(&stored, Path::new(&format!("/p{index}")));
        }
        let projects = parse(&stored);
        assert_eq!(projects.len(), MAX_RECENT);
        assert_eq!(projects[0], Path::new(&format!("/p{}", MAX_RECENT + 4)));
    }
}
