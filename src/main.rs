mod appearance;
mod claude;
mod diff_view;
mod editor;
mod editor_ops;
mod editors;
mod explorer;
mod file_menu;
mod format;
mod fsops;
mod ghost;
mod git;
mod icons;
mod inline_chat;
mod keymap;
mod layout;
mod lsp;
mod markdown_view;
mod picker;
mod project_color;
mod recent;
mod sidebar;
mod source_control;
mod statusbar;
mod syntax;
mod terminal;
mod transfer;
mod workspace;

use gpui::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use std::path::PathBuf;
use workspace::Workspace;

/// Si existe, S-IDE se queda en primer plano en vez de soltar la terminal.
const FOREGROUND_VAR: &str = "SIDE_FOREGROUND";

/// Como `code .`: relanza S-IDE en segundo plano, en su propio grupo de procesos (así
/// ni Ctrl-C ni cerrar la terminal lo matan), y devuelve la terminal enseguida.
fn detach() -> bool {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else { return false };
    Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(FOREGROUND_VAR, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .is_ok()
}

fn main() {
    if std::env::var_os(FOREGROUND_VAR).is_none() && detach() {
        return;
    }

    // `side [carpeta]` abre esa carpeta. Sin argumento: la carpeta actual si es un
    // repositorio (lanzado desde una terminal), si no el último proyecto abierto.
    // La ruta se canonicaliza para que `side .` tenga nombre y se guarde bien en recientes.
    let argument = std::env::args().nth(1).map(|arg| {
        let path = std::path::PathBuf::from(arg);
        std::fs::canonicalize(&path).unwrap_or(path)
    });
    let current = std::env::current_dir().ok().filter(|dir| git::is_repository(dir));
    let start_dir = argument.or(current).or_else(|| recent::load().into_iter().next());

    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx: &mut App| {
        gpui_kit::init(cx);
        syntax::init();
        ghost::load();
        format::load();
        appearance::init(cx);
        keymap::init(cx);

        open_workspace_window(start_dir, cx);
        cx.activate(true);
        show_build_number();
    });
}

/// Pone el número de versión en la insignia del icono del Dock (ver `build.rs`).
#[cfg(target_os = "macos")]
fn show_build_number() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    // Instalado con scripts/bundle-macos.sh: la versión en romanos (I, II…), la misma del icono.
    let number = option_env!("SIDE_INSTALL_ROMAN").unwrap_or(env!("SIDE_BUILD_NUMBER"));
    let label = NSString::from_str(number);
    NSApplication::sharedApplication(main_thread).dockTile().setBadgeLabel(Some(&label));
}

#[cfg(not(target_os = "macos"))]
fn show_build_number() {}

/// Abre una ventana de S-IDE con su propio espacio de trabajo. Sin carpeta, la ventana
/// arranca ofreciendo elegir proyecto (como la ventana nueva de VSCode, ⇧⌘N).
pub fn open_workspace_window(start_dir: Option<PathBuf>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1440.0), px(860.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Workspace::new(start_dir, window, cx))
    })
    .expect("no se pudo abrir la ventana");
}
