//! Operaciones de archivos del explorador: crear, renombrar y enviar a la papelera.
//! Todas trabajan con rutas relativas a la raíz del proyecto y nunca salen de ella.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result, bail};

/// Une `dir` (relativa, o vacía para la raíz) con el nombre escrito por el usuario y
/// comprueba que el resultado sea una ruta relativa limpia dentro del proyecto.
/// El nombre puede traer subcarpetas (`a/b.rs`), como en VSCode.
pub fn join(dir: &str, name: &str) -> Result<String> {
    let name = name.trim().trim_matches('/');
    if name.is_empty() {
        bail!("Falta el nombre");
    }
    let joined = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    let mut parts = Vec::new();
    for component in Path::new(&joined).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => bail!("El nombre no puede salir de la carpeta del proyecto"),
        }
    }
    if parts.is_empty() || parts.iter().any(|part| part == ".git") {
        bail!("Ese nombre no es válido");
    }
    Ok(parts.join("/"))
}

/// Carpeta que contiene a `path` ("" si está en la raíz).
pub fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |index| &path[..index])
}

pub fn create_file(root: &Path, dir: &str, name: &str) -> Result<String> {
    let relative = join(dir, name)?;
    let path = root.join(&relative);
    if path.exists() {
        bail!("Ya existe {relative}");
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::File::create_new(&path).with_context(|| format!("no se pudo crear {relative}"))?;
    Ok(relative)
}

pub fn create_dir(root: &Path, dir: &str, name: &str) -> Result<String> {
    let relative = join(dir, name)?;
    let path = root.join(&relative);
    if path.exists() {
        bail!("Ya existe {relative}");
    }
    std::fs::create_dir_all(&path).with_context(|| format!("no se pudo crear {relative}"))?;
    Ok(relative)
}

/// Renombra (o mueve, si el nombre nuevo trae subcarpetas) dentro de la misma carpeta.
pub fn rename(root: &Path, path: &str, new_name: &str) -> Result<String> {
    let relative = join(parent(path), new_name)?;
    if relative == path {
        return Ok(relative);
    }
    let target = root.join(&relative);
    // En discos que no distinguen mayúsculas, cambiar solo eso "ya existe": se permite.
    if target.exists() && !relative.eq_ignore_ascii_case(path) {
        bail!("Ya existe {relative}");
    }
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::rename(root.join(path), &target)
        .with_context(|| format!("no se pudo renombrar {path}"))?;
    Ok(relative)
}

/// Envía a la papelera del sistema (se puede recuperar desde ahí).
pub fn trash(root: &Path, path: &str) -> Result<()> {
    let relative = join("", path)?;
    let target: PathBuf = root.join(relative);
    trash::delete(&target).with_context(|| format!("no se pudo enviar {path} a la papelera"))
}

/// Ruta de `path` tras renombrar `old` a `new`, si `path` es `old` o está dentro.
pub fn moved(path: &str, old: &str, new: &str) -> Option<String> {
    if path == old {
        return Some(new.to_string());
    }
    let rest = path.strip_prefix(old)?.strip_prefix('/')?;
    Some(format!("{new}/{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("s-ide-test-{}-fs-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn joins_names_and_rejects_escapes() {
        assert_eq!(join("src", " main.rs ").unwrap(), "src/main.rs");
        assert_eq!(join("", "a/b/c.rs").unwrap(), "a/b/c.rs");
        assert_eq!(join("src", "./x.rs").unwrap(), "src/x.rs");
        assert!(join("src", "").is_err());
        assert!(join("src", "../fuera.rs").is_err());
        assert!(join("", "/etc/passwd").is_ok_and(|path| path == "etc/passwd"));
        assert!(join("", ".git/config").is_err());
    }

    #[test]
    fn finds_parents_and_moved_paths() {
        assert_eq!(parent("src/a/b.rs"), "src/a");
        assert_eq!(parent("b.rs"), "");
        assert_eq!(moved("src/a/b.rs", "src/a", "src/z").as_deref(), Some("src/z/b.rs"));
        assert_eq!(moved("src/a", "src/a", "src/z").as_deref(), Some("src/z"));
        assert_eq!(moved("src/ab.rs", "src/a", "src/z"), None);
    }

    #[test]
    fn creates_renames_and_refuses_to_overwrite() {
        let root = temp_root("ops");

        assert_eq!(create_file(&root, "", "src/lib/a.rs").unwrap(), "src/lib/a.rs");
        assert!(root.join("src/lib/a.rs").is_file());
        assert!(create_file(&root, "src/lib", "a.rs").is_err());

        assert_eq!(create_dir(&root, "src", "vacia").unwrap(), "src/vacia");
        assert!(root.join("src/vacia").is_dir());
        assert!(create_dir(&root, "src", "vacia").is_err());

        assert_eq!(rename(&root, "src/lib/a.rs", "b.rs").unwrap(), "src/lib/b.rs");
        assert!(root.join("src/lib/b.rs").is_file() && !root.join("src/lib/a.rs").exists());

        create_file(&root, "src/lib", "c.rs").unwrap();
        assert!(rename(&root, "src/lib/b.rs", "c.rs").is_err());
        assert_eq!(rename(&root, "src/lib", "core").unwrap(), "src/core");
        assert!(root.join("src/core/b.rs").is_file());

        std::fs::remove_dir_all(&root).unwrap();
    }
}
