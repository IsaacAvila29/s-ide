# S-IDE: guía de desarrollo

Editor de código de escritorio hecho con GPUI (vía `gpui-kit`). Binario: `side`. Bundle de macOS: `S-IDE.app`.

## Requisitos

- Rust y Cargo (probado con cargo 1.98.1). Edición 2024.
- macOS para la insignia del Dock y el bundle (`scripts/bundle-macos.sh`). El resto compila en otros sistemas, pero sin esas partes.
- Python 3 solo si vas a regenerar iconos (`scripts/gen-icons.py`).

## Mapa del código

Punto de entrada: `src/main.rs`. Abre la ventana (`open_workspace_window`), registra los atajos (`keymap::init`) y pone el número de compilación en el Dock.

| Archivo / carpeta | Qué hace |
|---|---|
| `main.rs` | Arranque. Sin argumentos abre la carpeta actual si es un repo, si no el último proyecto reciente. Se relanza en segundo plano salvo que `SIDE_FOREGROUND` esté definido. |
| `workspace.rs` | Ventana principal: layout, pestañas, proyecto abierto. |
| `editor.rs`, `editor_ops.rs`, `editors.rs` | Editor de texto y sus operaciones. |
| `syntax/` | Resaltado de sintaxis con tree-sitter. |
| `lsp/` | Cliente de servidores de lenguaje (diagnósticos, sugerencias). |
| `format.rs` | Formateo de documento y formatear al guardar. |
| `ghost.rs` | Sugerencias en línea ("ghost text"). |
| `inline_chat.rs`, `claude.rs` | Chat con Claude dentro del editor. |
| `terminal/` | Terminal integrada (`alacritty_terminal`). |
| `explorer.rs`, `sidebar.rs`, `file_menu.rs`, `fsops.rs` | Explorador de archivos y operaciones sobre archivos. |
| `transfer.rs` | Meter y sacar archivos: arrastrar con Finder, ⌘C/⌘V, importar y exportar. |
| `markdown_view.rs` | Pestaña de vista previa de Markdown. |
| `git.rs`, `diff_view.rs`, `source_control.rs` | Git: repositorio, diffs y control de código fuente. |
| `picker.rs` | Paleta de comandos y selectores genéricos. |
| `appearance.rs` | Fuentes y colores de los componentes de `gpui-kit` y del resaltado de sintaxis. Los colores de nuestras vistas van escritos en cada una (`.bg(rgb(0x252526))`). |
| `project_color.rs` | Color de la barra del proyecto, guardado por proyecto en `~/Documents/side-config/colores.json`. |
| `keymap.rs` | Tabla única de atajos con los valores por defecto de VSCode en macOS (lista en `ATAJOS.md`). |
| `statusbar.rs`, `layout.rs` | Barra de estado y disposición de paneles. |
| `recent.rs` | Lista de proyectos recientes. |
| `icons.rs` + `assets/icons/` | Iconos SVG del explorador, estilo Material Icon Theme. |
| `build.rs` | Número de compilación (ver abajo). |
| `scripts/bundle-macos.sh` | Compila en release e instala `/Applications/S-IDE.app`. |

Hay un archivo `src/holamundo.rs` que **no** está declarado en `main.rs` (no se compila). Si no lo necesitas, se puede borrar.

## Cómo compilar y probar

### Probar mientras desarrollas

```sh
cargo run -- .                 # abre la carpeta actual
SIDE_FOREGROUND=1 cargo run -- .   # sin relanzar en segundo plano; ves errores en la terminal
```

Tienes que estar en la raíz del proyecto (`taller/`).

### Instalar una versión para usarla como app

```sh
scripts/bundle-macos.sh            # instala en /Applications/S-IDE.app
scripts/bundle-macos.sh ~/Desktop  # instala en otra carpeta
```

El script hace `cargo build --release --bin side`, crea el bundle, lo firma de forma ad hoc y lo copia. Si ya tenías S-IDE abierta, ciérrala antes de volver a instalar.

### Verificaciones útiles

```sh
cargo check                   # compila sin generar binario: lo más rápido para errores de tipos
cargo clippy                  # lints
cargo test <nombre_del_test>  # solo los tests que te interesan
cargo fmt                     # formato (si lo usas)
```

Política del proyecto (de `~/.claude/CLAUDE.md`): no correr toda la suite de tests ni los e2e en cada paso. Primero termina la implementación; al final corre solo los tests de lo que tocaste, más typecheck y lint, una vez.

## Número de compilación

`build.rs` calcula un hash de `src/`, `assets/`, `Cargo.toml` y `build.rs`, y lo guarda en `target/build-number` como `número hash`.

- Si el código cambió desde la última compilación, el número sube en 1.
- Si no cambió (volver a compilar lo mismo, clippy, tests), el número se mantiene.
- La app muestra el número en la insignia del icono del Dock.

Para resetearlo, borra `target/build-number`. El siguiente build empieza de nuevo en 1.

## Estado actual del repositorio

- Rama `master`. Hay cambios sin commitear en `Cargo.lock`, `Cargo.toml` y `src/main.rs`, y `build.rs` aún no está en git.
- `.gitignore` solo ignora `/target`.
- No hay README en la raíz; este archivo es la documentación de desarrollo.

## Dependencias clave

- `gpui-kit` (fijada a `=0.11.0`) y `gpui` (`gpui-pre` `=0.3.14`). Van fijadas porque son compatibles entre sí; no las subas sin probar.
- `alacritty_terminal` (`=0.26.0`) para la terminal.
- `tree-sitter` y gramáticas para resaltado.
- `lsp-types` (`0.97`) para los servidores de lenguaje.
- `objc2*` solo en macOS, para la insignia del Dock.
