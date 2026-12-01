//! Preferencias de distribución de la ventana, guardadas en `~/.config/s-ide/`.

use std::path::PathBuf;

fn terminal_position_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config").join("s-ide").join("terminal-position"))
}

/// ¿Van las terminales abajo (como el panel de VSCode)? Por defecto, a la derecha.
pub fn terminal_bottom() -> bool {
    terminal_position_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|text| text.trim() == "bottom")
}

pub fn set_terminal_bottom(bottom: bool) {
    let Some(path) = terminal_position_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, if bottom { "bottom\n" } else { "right\n" });
}
