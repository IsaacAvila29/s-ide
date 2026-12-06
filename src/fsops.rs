//! Operaciones de archivos del explorador: crear, renombrar, mover, enviar a la papelera y
//! meter o sacar archivos de otras carpetas. Las rutas del proyecto son relativas a su raíz
//! y nunca salen de ella; solo `import` y `export` tocan rutas de fuera.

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

/// Mueve `path` (relativa) a la carpeta `dir` (relativa, "" es la raíz), conservando su
/// nombre. Es lo que hace arrastrar dentro del explorador.
pub fn move_into(root: &Path, path: &str, dir: &str) -> Result<String> {
    let path = join("", path)?;
    if parent(&path) == dir {
        return Ok(path);
    }
    if dir == path || dir.starts_with(&format!("{path}/")) {
        bail!("No se puede mover una carpeta dentro de sí misma");
    }
    let name = path.rsplit('/').next().unwrap_or(&path);
    let relative = join(dir, name)?;
    let target = root.join(&relative);
    if target.exists() {
        bail!("Ya existe {relative}");
    }
    std::fs::rename(root.join(&path), &target)
        .with_context(|| format!("no se pudo mover {path}"))?;
    Ok(relative)
}

/// Copiar o mover, al meter archivos de fuera o al sacarlos.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transfer {
    Copy,
    Move,
}

/// Mete en la carpeta `dir` del proyecto archivos o carpetas de cualquier sitio (Finder,
/// el Escritorio...). Si el nombre ya existe se usa «nombre 2», como Finder. Devuelve las
/// rutas relativas creadas. Si algo falla, lo ya hecho se queda y se informa del error.
pub fn import(root: &Path, dir: &str, sources: &[PathBuf], transfer: Transfer) -> Result<Vec<String>> {
    let folder = match dir.is_empty() {
        true => root.to_path_buf(),
        false => root.join(join("", dir)?),
    };
    std::fs::create_dir_all(&folder)?;
    let mut created = Vec::new();
    for source in sources {
        let target = transfer_one(source, &folder, transfer)?;
        let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        created.push(join(dir, &name)?);
    }
    Ok(created)
}

/// Saca copias de archivos del proyecto a una carpeta de fuera (el Escritorio, la que se
/// elija). Devuelve las rutas creadas.
pub fn export(root: &Path, paths: &[String], destination: &Path) -> Result<Vec<PathBuf>> {
    paths
        .iter()
        .map(|path| {
            let source = if path.is_empty() { root.to_path_buf() } else { root.join(join("", path)?) };
            transfer_one(&source, destination, Transfer::Copy)
        })
        .collect()
}

/// Copia o mueve `source` dentro de la carpeta `folder`, con un nombre libre.
fn transfer_one(source: &Path, folder: &Path, transfer: Transfer) -> Result<PathBuf> {
    let metadata = std::fs::symlink_metadata(source)
        .with_context(|| format!("no existe {}", source.display()))?;
    let name = source
        .file_name()
        .with_context(|| format!("{} no tiene nombre", source.display()))?
        .to_string_lossy()
        .into_owned();
    // Meter una carpeta en sí misma (o en una de sus subcarpetas) no tendría fin.
    let canonical_source = source.canonicalize().unwrap_or_else(|_| source.to_path_buf());
    let canonical_folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    if metadata.is_dir() && canonical_folder.starts_with(&canonical_source) {
        bail!("No se puede meter la carpeta «{name}» dentro de sí misma");
    }
    // Soltar un archivo en la carpeta donde ya está no hace nada.
    if transfer == Transfer::Move && canonical_source.parent() == Some(canonical_folder.as_path()) {
        return Ok(source.to_path_buf());
    }
    let target = folder.join(free_name(folder, &name));
    match transfer {
        Transfer::Copy => copy_recursive(source, &target),
        Transfer::Move => match std::fs::rename(source, &target) {
            Ok(()) => Ok(()),
            // Entre discos distintos no se puede renombrar: se copia y se borra el original.
            Err(error) if error.raw_os_error() == Some(18) => {
                copy_recursive(source, &target)?;
                match metadata.is_dir() {
                    true => std::fs::remove_dir_all(source),
                    false => std::fs::remove_file(source),
                }
                .with_context(|| format!("se copió, pero no se pudo borrar {}", source.display()))
            }
            Err(error) => Err(error.into()),
        },
    }
    .with_context(|| format!("no se pudo traer «{name}»"))?;
    Ok(target)
}

/// Primer nombre libre en `folder`: `name`, luego «name 2», «name 3»... con la extensión
/// al final (`foto 2.png`), como hace Finder.
pub fn free_name(folder: &Path, name: &str) -> String {
    if std::fs::symlink_metadata(folder.join(name)).is_err() {
        return name.to_string();
    }
    let (stem, extension) = match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    };
    (2..)
        .map(|number| format!("{stem} {number}{extension}"))
        .find(|candidate| std::fs::symlink_metadata(folder.join(candidate)).is_err())
        .expect("siempre hay un número libre")
}

fn copy_recursive(source: &Path, target: &Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(std::fs::read_link(source)?, target)?;
        #[cfg(not(unix))]
        std::fs::copy(source, target)?;
    } else if metadata.is_dir() {
        std::fs::create_dir(target)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        std::fs::copy(source, target)?;
    }
    Ok(())
}

/// Carpeta del Escritorio del usuario.
pub fn desktop() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Desktop"))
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

    #[test]
    fn picks_free_names_like_finder() {
        let root = temp_root("names");
        assert_eq!(free_name(&root, "foto.png"), "foto.png");
        std::fs::write(root.join("foto.png"), "").unwrap();
        assert_eq!(free_name(&root, "foto.png"), "foto 2.png");
        std::fs::write(root.join("foto 2.png"), "").unwrap();
        assert_eq!(free_name(&root, "foto.png"), "foto 3.png");
        std::fs::create_dir(root.join("docs")).unwrap();
        assert_eq!(free_name(&root, "docs"), "docs 2");
        std::fs::write(root.join(".env"), "").unwrap();
        assert_eq!(free_name(&root, ".env"), ".env 2");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn moves_inside_the_project() {
        let root = temp_root("move");
        create_file(&root, "", "src/a.rs").unwrap();
        create_dir(&root, "", "lib").unwrap();

        assert_eq!(move_into(&root, "src/a.rs", "lib").unwrap(), "lib/a.rs");
        assert!(root.join("lib/a.rs").is_file() && !root.join("src/a.rs").exists());
        // A su propia carpeta: no hace nada.
        assert_eq!(move_into(&root, "lib/a.rs", "lib").unwrap(), "lib/a.rs");
        assert_eq!(move_into(&root, "lib", "").unwrap(), "lib");
        // Una carpeta no entra en sí misma ni en sus subcarpetas.
        create_dir(&root, "lib", "sub").unwrap();
        assert!(move_into(&root, "lib", "lib/sub").is_err());
        assert!(move_into(&root, "lib", "lib").is_err());
        // No pisa lo que ya existe.
        create_file(&root, "src", "a.rs").unwrap();
        assert!(move_into(&root, "src/a.rs", "lib").is_err());
        assert_eq!(move_into(&root, "lib", "src").unwrap(), "src/lib");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn imports_and_exports_files_from_other_folders() {
        let root = temp_root("import-project");
        let outside = temp_root("import-outside");
        std::fs::write(outside.join("nota.md"), "hola").unwrap();
        std::fs::create_dir_all(outside.join("fotos/viaje")).unwrap();
        std::fs::write(outside.join("fotos/viaje/a.png"), "png").unwrap();
        std::fs::write(root.join("nota.md"), "ya estaba").unwrap();

        // Copiar deja el original; un nombre repetido pasa a «nombre 2».
        let created =
            import(&root, "", &[outside.join("nota.md")], Transfer::Copy).unwrap();
        assert_eq!(created, ["nota 2.md"]);
        assert!(outside.join("nota.md").exists());
        assert_eq!(std::fs::read_to_string(root.join("nota 2.md")).unwrap(), "hola");

        // Mover se lleva las carpetas enteras y las quita de su sitio.
        let created =
            import(&root, "assets", &[outside.join("fotos")], Transfer::Move).unwrap();
        assert_eq!(created, ["assets/fotos"]);
        assert!(root.join("assets/fotos/viaje/a.png").is_file());
        assert!(!outside.join("fotos").exists());

        // Una carpeta del proyecto no se mete dentro de sí misma.
        assert!(import(&root, "assets/fotos", &[root.join("assets")], Transfer::Copy).is_err());

        // Sacar copias a otra carpeta.
        let exported = export(&root, &["assets".to_string(), "nota.md".to_string()], &outside).unwrap();
        assert_eq!(exported, [outside.join("assets"), outside.join("nota 2.md")]);
        assert!(outside.join("assets/fotos/viaje/a.png").is_file());
        assert!(root.join("assets/fotos/viaje/a.png").is_file());

        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
