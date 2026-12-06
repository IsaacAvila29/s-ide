# S-IDE

Editor de código de escritorio, escrito en Rust con [GPUI](https://www.gpui.rs/) (vía `gpui-kit`),
pensado para trabajar con varios agentes de IA en paralelo sobre el mismo repositorio. Se usa
como VSCode (mismos atajos de macOS), pero organiza el trabajo en **agentes**: cada agente es
una rama de git con su propio worktree, sus terminales y sus archivos abiertos.

El ejecutable se llama `side`, así que un proyecto se abre con `side .`, igual que `code .`.

## Qué trae

### Agentes y worktrees
- Barra lateral con un agente por worktree del repositorio. El worktree principal aparece primero.
- **Nuevo agente** crea una rama y su worktree en un solo paso; al cambiar de agente cambian el
  explorador, las terminales y el control de código fuente.

### Editor
- Pestañas en uno o varios grupos lado a lado (⌘\ divide), arrastrables entre grupos.
- Resaltado de sintaxis con tree-sitter para unos 25 lenguajes (Rust, TypeScript/TSX,
  JavaScript/JSX, Python, Go, C/C++, Java, Kotlin, Swift, C#, PHP, Ruby, HTML, CSS, SQL,
  Markdown, YAML, TOML, Svelte, Astro, GraphQL...).
- Atajos de edición de VSCode en macOS: mover y duplicar líneas, cursores múltiples, unir
  líneas, etc. La lista completa está en [`docs/ATAJOS.md`](docs/ATAJOS.md).
- **Lector de Markdown**: ⇧⌘V abre la vista previa y ⌘K V la abre al lado. También se abre con
  el botón M↓ o con el clic derecho. Muestra títulos, tablas, código resaltado, imágenes del
  proyecto y el frontmatter. Sigue al texto mientras escribes, y los enlaces a otros archivos
  del proyecto los abren.
- Formatear documento (⇧⌥F) y formatear al guardar, con formateadores externos (Prettier,
  Ruff...) o con el del servidor de lenguaje.

### Servidores de lenguaje (LSP)
- Ir a la definición (⌘clic, F12), autocompletado, ayuda al pasar el ratón y diagnósticos.
- Servidores conocidos ya configurados (Rust, TypeScript/React, Python, Go...). Se pueden
  cambiar, desactivar o añadir otros en `~/.config/s-ide/lsp.json`.

### IA con Claude
- **Sugerencias fantasma**: mientras escribes, Claude propone la continuación en gris; Tab la acepta.
- **Chat en línea** (⌘I): pides un cambio sobre la selección y Claude lo reescribe.
- Usa el CLI `claude` (Claude Code) instalado en la máquina, con la sesión que ya tengas
  iniciada. El editor nunca lee ni guarda credenciales. El modelo del chat se puede cambiar
  con `SIDE_CLAUDE_MODEL`.

### Terminal
- Terminal integrada (basada en `alacritty_terminal`), con pestañas y divisiones por agente.
- Se coloca a la derecha o abajo, como el panel de VSCode.

### Git y GitHub
- Panel de control de código fuente: cambios en stage y sin stage, commit, sincronizar con el
  remoto y diff de cada archivo.
- Diff en línea en una pestaña, como el de VSCode.
- Barra de estado con la rama, el estado de sincronización, los cambios pendientes y el
  repositorio y pull request de GitHub (vía `gh`).

### Explorador e interfaz
- Explorador de archivos con iconos estilo Material Icon Theme; crear, renombrar y enviar a la
  papelera desde el menú contextual. Muestra los `.env` aunque estén ignorados.
- **Meter y sacar archivos**: arrastra desde Finder o el Escritorio al explorador y el archivo
  se *mueve* a esa carpeta del proyecto. Si arrastras del explorador a Finder o al Escritorio,
  se deja una *copia*. Dentro del explorador, arrastrar mueve el archivo de carpeta. También
  sirven ⌘C / ⌘V con Finder (en los dos sentidos, copiando) y, en el clic derecho,
  «Mover archivos aquí…», «Copiar al Escritorio» y «Exportar a…». Si el nombre ya existe,
  se usa «nombre 2», como en Finder.
- Abrir archivo rápido (⌘P) y paleta de comandos.
- Aspecto clásico de Windows XP, al estilo de Code::Blocks.
- Proyectos recientes: sin argumentos, `side` abre la carpeta actual si es un repo, o el último
  proyecto.
- En macOS, el icono del Dock muestra el número de compilación.

## Requisitos

- Rust y Cargo (edición 2024).
- macOS para el bundle `.app` y la insignia del Dock. El resto compila en otros sistemas.
- Opcional: `claude` (Claude Code) para las funciones de IA, `gh` para la información de
  GitHub y los servidores de lenguaje y formateadores que quieras usar.

## Uso

```sh
cargo run -- .                      # abre la carpeta actual
SIDE_FOREGROUND=1 cargo run -- .    # sin relanzar en segundo plano, con los errores en la terminal
scripts/bundle-macos.sh             # compila en release e instala /Applications/S-IDE.app
```

## Configuración

Todo vive en `~/.config/s-ide/`:

| Archivo | Para qué |
|---|---|
| `lsp.json` | Servidores de lenguaje (`servers`), extensiones (`extensions`) y formateadores (`formatters`). |
| `recent` | Proyectos abiertos recientemente. |
| Preferencias de distribución | Posición de las terminales y paneles. |

## Documentación

- [`docs/DESARROLLO.md`](docs/DESARROLLO.md): mapa del código, cómo compilar, probar e instalar.
- [`docs/ATAJOS.md`](docs/ATAJOS.md): atajos de teclado.
# s-ide
