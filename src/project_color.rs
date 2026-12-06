//! Color de la barra del proyecto (arriba en la barra lateral), guardado por proyecto en
//! `~/Documents/side-config/colores.json`, así:
//!
//! ```json
//! { "/Users/isaac/Desktop/Proyectos/taller": "#3A1F5D" }
//! ```

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use gpui::{Hsla, rgb};
use gpui_kit::component::Colorize;

/// Ruta del archivo; `None` si no se sabe cuál es la carpeta personal.
fn archivo() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Documents").join("side-config").join("colores.json"))
}

/// Fondo de la barra cuando el proyecto no tiene color guardado.
pub const FONDO_POR_DEFECTO: u32 = 0x252526;

/// Todos los colores guardados (ruta del proyecto → color en hex). Si el archivo no existe
/// o no es JSON válido, devuelve la lista vacía.
fn cargar_de(path: &Path) -> HashMap<String, String> {
    leer(path).unwrap_or_default()
}

/// Como `cargar_de`, pero distingue el archivo roto (`None`) del que aún no existe (lista
/// vacía), para no pisar un archivo que se editó a mano y quedó mal.
fn leer(path: &Path) -> Option<HashMap<String, String>> {
    match fs::read_to_string(path) {
        Ok(texto) => serde_json::from_str(&texto).ok(),
        Err(_) => Some(HashMap::new()),
    }
}

/// Crea la carpeta si falta. Si no se puede escribir, no pasa nada: el color se ve igual
/// hasta cerrar la ventana, solo que no se recuerda.
fn guardar_en(path: &Path, colores: &HashMap<String, String>) {
    if let Some(carpeta) = path.parent() {
        let _ = fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(colores) {
        let _ = fs::write(path, texto);
    }
}

/// Color guardado para un proyecto, si tiene uno.
pub fn color_de(proyecto: &Path) -> Option<Hsla> {
    let colores = cargar_de(&archivo()?);
    let hex = colores.get(&*proyecto.to_string_lossy())?;
    Hsla::parse_hex(hex).ok()
}

pub fn guardar_color(proyecto: &Path, color: Hsla) {
    if let Some(path) = archivo() {
        guardar_color_en(&path, proyecto, color);
    }
}

/// Si el archivo está roto no se toca: se perderían los colores de los demás proyectos.
fn guardar_color_en(path: &Path, proyecto: &Path, color: Hsla) {
    let Some(mut colores) = leer(path) else { return };
    colores.insert(proyecto.to_string_lossy().into_owned(), a_hex(color));
    guardar_en(path, &colores);
}

/// Color en texto `#RRGGBB` (o `#RRGGBBAA` si es transparente). Redondea cada canal: el
/// `to_hex` de gpui-kit trunca y `#3A1F5D` acabaría guardado como `#3A1E5D`.
fn a_hex(color: Hsla) -> String {
    let c = color.to_rgb();
    let canal = |valor: f32| (valor * 255.0).round() as u8;
    let hex = format!("#{:02X}{:02X}{:02X}", canal(c.r), canal(c.g), canal(c.b));
    if c.a < 1.0 { format!("{hex}{:02X}", canal(c.a)) } else { hex }
}

/// Negro sobre fondos claros y blanco sobre oscuros, para que el texto siempre se lea.
pub fn texto_sobre(fondo: Hsla) -> Hsla {
    let c = fondo.to_rgb();
    let luminancia = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if luminancia > 0.5 { rgb(0x000000).into() } else { rgb(0xffffff).into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpeta_temporal(nombre: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("side-test-{}-{nombre}", std::process::id()))
    }

    #[test]
    fn guarda_y_vuelve_a_leer() {
        let carpeta = carpeta_temporal("guarda");
        let archivo = carpeta.join("sub").join("colores.json");
        let colores = HashMap::from([("/p".to_string(), "#3A1F5D".to_string())]);

        guardar_en(&archivo, &colores);

        assert_eq!(cargar_de(&archivo), colores);
        let _ = fs::remove_dir_all(carpeta);
    }

    #[test]
    fn archivo_roto_o_ausente_es_vacio() {
        let carpeta = carpeta_temporal("roto");
        assert!(cargar_de(&carpeta.join("no-existe.json")).is_empty());

        fs::create_dir_all(&carpeta).unwrap();
        let roto = carpeta.join("colores.json");
        fs::write(&roto, "{no es json").unwrap();
        assert!(cargar_de(&roto).is_empty());
        let _ = fs::remove_dir_all(carpeta);
    }

    #[test]
    fn no_pisa_un_archivo_roto() {
        let carpeta = carpeta_temporal("no-pisa");
        fs::create_dir_all(&carpeta).unwrap();
        let roto = carpeta.join("colores.json");
        fs::write(&roto, "{no es json").unwrap();

        guardar_color_en(&roto, Path::new("/p"), rgb(0x3a1f5d).into());

        assert_eq!(fs::read_to_string(&roto).unwrap(), "{no es json");
        let _ = fs::remove_dir_all(carpeta);
    }

    #[test]
    fn guardar_color_conserva_los_demas() {
        let carpeta = carpeta_temporal("conserva");
        let archivo = carpeta.join("colores.json");
        guardar_en(&archivo, &HashMap::from([("/otro".to_string(), "#112233".to_string())]));

        guardar_color_en(&archivo, Path::new("/p"), rgb(0x3a1f5d).into());

        let colores = cargar_de(&archivo);
        assert_eq!(colores.get("/otro").map(String::as_str), Some("#112233"));
        assert_eq!(colores.get("/p").map(String::as_str), Some("#3A1F5D"));
        let _ = fs::remove_dir_all(carpeta);
    }

    #[test]
    fn a_hex_devuelve_el_mismo_color() {
        assert_eq!(a_hex(Hsla::parse_hex("#3A1F5D").unwrap()), "#3A1F5D");
        assert_eq!(a_hex(Hsla::parse_hex("#FF000080").unwrap()), "#FF000080");
    }

    #[test]
    fn texto_negro_en_fondo_claro_y_blanco_en_oscuro() {
        let negro: Hsla = rgb(0x000000).into();
        let blanco: Hsla = rgb(0xffffff).into();
        assert_eq!(texto_sobre(rgb(0xffff00).into()), negro);
        assert_eq!(texto_sobre(rgb(0x252526).into()), blanco);
    }
}
