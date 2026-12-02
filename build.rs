//! Número de compilación: sube en 1 cada vez que se compila código distinto y la app lo
//! muestra en la insignia de su icono del Dock, para saber qué versión está corriendo.
//!
//! Se guarda junto con un hash de las fuentes en `target/build-number`, así que volver a
//! compilar lo mismo (o pasar clippy o los tests sobre el mismo código) no lo cambia.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

const INPUTS: &[&str] = &["src", "assets", "Cargo.toml", "build.rs"];

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    for input in INPUTS {
        println!("cargo:rerun-if-changed={input}");
    }

    let mut hasher = DefaultHasher::new();
    for input in INPUTS {
        hash_path(&root.join(input), &root, &mut hasher);
    }
    let hash = format!("{:016x}", hasher.finish());

    let store = root.join("target").join("build-number");
    let (last, last_hash) = fs::read_to_string(&store)
        .ok()
        .and_then(|text| {
            let (number, hash) = text.trim().split_once(' ')?;
            Some((number.parse::<u64>().ok()?, hash.to_string()))
        })
        .unwrap_or((0, String::new()));
    let number = if last_hash == hash { last.max(1) } else { last + 1 };
    if number != last || last_hash != hash {
        let _ = fs::create_dir_all(store.parent().unwrap());
        let _ = fs::write(&store, format!("{number} {hash}\n"));
    }
    println!("cargo:rustc-env=SIDE_BUILD_NUMBER={number}");
}

fn hash_path(path: &Path, root: &Path, hasher: &mut DefaultHasher) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> =
            fs::read_dir(path).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for entry in entries {
            hash_path(&entry, root, hasher);
        }
    } else if let Ok(bytes) = fs::read(path) {
        path.strip_prefix(root).unwrap_or(path).hash(hasher);
        bytes.hash(hasher);
    }
}
