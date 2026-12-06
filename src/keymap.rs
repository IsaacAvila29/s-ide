//! Tabla única de atajos, con los valores por defecto de VSCode en macOS.
//!
//! Los atajos propios del campo de edición (buscar, deshacer, cursores múltiples, sangría,
//! copiar/pegar...) los registra `gpui-kit` en su contexto `Input`; aquí solo se añaden los
//! que faltan o los que VSCode asigna a otra tecla.

use gpui::{Action, App, KeyBinding, Menu, MenuItem, NoAction};
use gpui_kit::{actions, component::input};

use crate::palette;

actions!(
    s_ide,
    [
        Quit,
        // Terminal
        Copy,
        Paste,
        NewTerminal,
        NewExternalTerminal,
        CloseTab,
        NextTab,
        PrevTab,
        FocusTerminal,
        // Espacio de trabajo
        NewWindow,
        OpenRepository,
        OpenFile,
        CommandPalette,
        SelectTheme,
        ToggleGhost,
        OpenLanguageServers,
        FormatDocument,
        ToggleFormatOnSave,
        NextTheme,
        UseTheme1,
        UseTheme2,
        UseTheme3,
        UseTheme4,
        ToggleSidebar,
        FocusExplorer,
        FocusEditor,
        NewAgent,
        CloseAgent,
        CloseEditor,
        CloseOtherEditors,
        CloseEditorsToRight,
        CloseSavedEditors,
        CloseAllEditors,
        SplitEditor,
        SplitTerminal,
        FocusNextGroup,
        FocusPreviousGroup,
        ShowSourceControl,
        ToggleTerminalPanel,
        ToggleTerminalPosition,
        SelectAgent1,
        SelectAgent2,
        SelectAgent3,
        SelectAgent4,
        SelectAgent5,
        SelectAgent6,
        SelectAgent7,
        SelectAgent8,
        SelectAgent9,
        // Explorador de archivos
        ExplorerUp,
        ExplorerDown,
        ExplorerOpen,
        ExplorerCollapse,
        ExplorerExpand,
        ExplorerRename,
        ExplorerTrash,
        ExplorerCopy,
        ExplorerPaste,
        ImportFiles,
        CopyToDesktop,
        // Markdown
        MarkdownPreview,
        MarkdownPreviewToSide,
        // Editor
        Save,
        InlineChat,
        GoToLine,
        FindNext,
        FindPrevious,
        ToggleComment,
        SelectNextOccurrence,
        MoveLineUp,
        MoveLineDown,
        DuplicateLineUp,
        DuplicateLineDown,
        DeleteLine,
        SelectLine,
        InsertLineBelow,
        InsertLineAbove,
        JoinLines,
        SelectAllOccurrences,
        CursorsAtLineEnds,
        AddLineComment,
        RemoveLineComment,
        ToggleBlockComment,
        JumpToBracket,
        ExpandSelection,
        ShrinkSelection,
        Fold,
        Unfold,
        ToggleFold,
        FoldAll,
        UnfoldAll,
        FoldLevel1,
        FoldLevel2,
        FoldLevel3,
        FoldLevel4,
        FoldLevel5,
        TrimWhitespace,
        ToggleWordWrap,
        Transpose,
        OpenLine,
    ]
);

pub fn init(cx: &mut App) {
    const TABS: Option<&str> = Some("TerminalTabs");
    const EDITOR: Option<&str> = Some("EditorPane");
    const EDITORS: Option<&str> = Some("Editors");
    const EXPLORER: Option<&str> = Some("Explorer");
    // El campo de código y su barra de búsqueda; el del chat en línea queda fuera.
    const CODE: Option<&str> = Some("CodeEditor > Input");

    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        // Espacio de trabajo
        KeyBinding::new("cmd-shift-n", NewWindow, None),
        KeyBinding::new("cmd-o", OpenRepository, None),
        KeyBinding::new("cmd-p", OpenFile, None),
        KeyBinding::new("cmd-shift-p", CommandPalette, None),
        KeyBinding::new("cmd-k cmd-t", SelectTheme, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-`", FocusTerminal, None),
        KeyBinding::new("ctrl-shift-`", NewTerminal, None),
        KeyBinding::new("cmd-shift-c", NewExternalTerminal, None),
        KeyBinding::new("cmd-shift-e", FocusExplorer, None),
        KeyBinding::new("ctrl-shift-g", ShowSourceControl, None),
        KeyBinding::new("cmd-j", ToggleTerminalPanel, None),
        KeyBinding::new("ctrl-1", FocusEditor, None),
        KeyBinding::new("cmd-1", SelectAgent1, None),
        KeyBinding::new("cmd-2", SelectAgent2, None),
        KeyBinding::new("cmd-3", SelectAgent3, None),
        KeyBinding::new("cmd-4", SelectAgent4, None),
        KeyBinding::new("cmd-5", SelectAgent5, None),
        KeyBinding::new("cmd-6", SelectAgent6, None),
        KeyBinding::new("cmd-7", SelectAgent7, None),
        KeyBinding::new("cmd-8", SelectAgent8, None),
        KeyBinding::new("cmd-9", SelectAgent9, None),
        // Terminal
        KeyBinding::new("cmd-c", Copy, Some("Terminal")),
        KeyBinding::new("cmd-v", Paste, Some("Terminal")),
        // gpui-kit usa Tab y Shift+Tab en `Root` para mover el foco; dentro de la terminal
        // se anulan para que lleguen al shell (autocompletar, cambio de modo de Claude Code).
        KeyBinding::new("tab", NoAction, Some("Terminal")),
        KeyBinding::new("shift-tab", NoAction, Some("Terminal")),
        KeyBinding::new("cmd-w", CloseTab, TABS),
        KeyBinding::new("cmd-\\", SplitTerminal, TABS),
        KeyBinding::new("ctrl-tab", NextTab, TABS),
        KeyBinding::new("ctrl-shift-tab", PrevTab, TABS),
        KeyBinding::new("cmd-shift-]", NextTab, TABS),
        KeyBinding::new("cmd-shift-[", PrevTab, TABS),
        // Explorador de archivos
        KeyBinding::new("up", ExplorerUp, EXPLORER),
        KeyBinding::new("down", ExplorerDown, EXPLORER),
        KeyBinding::new("enter", ExplorerOpen, EXPLORER),
        KeyBinding::new("left", ExplorerCollapse, EXPLORER),
        KeyBinding::new("right", ExplorerExpand, EXPLORER),
        KeyBinding::new("f2", ExplorerRename, EXPLORER),
        KeyBinding::new("cmd-backspace", ExplorerTrash, EXPLORER),
        // Con Finder: ⌘C aquí y ⌘V allí, o al revés.
        KeyBinding::new("cmd-c", ExplorerCopy, EXPLORER),
        KeyBinding::new("cmd-v", ExplorerPaste, EXPLORER),
        // Vista previa de Markdown, como en VSCode.
        KeyBinding::new("cmd-shift-v", MarkdownPreview, EDITORS),
        KeyBinding::new("cmd-k v", MarkdownPreviewToSide, EDITORS),
        // Pestañas de archivos
        KeyBinding::new("cmd-w", CloseEditor, EDITORS),
        KeyBinding::new("cmd-\\", SplitEditor, EDITORS),
        KeyBinding::new("cmd-k cmd-right", FocusNextGroup, None),
        KeyBinding::new("cmd-k cmd-left", FocusPreviousGroup, None),
        KeyBinding::new("cmd-alt-t", CloseOtherEditors, EDITORS),
        KeyBinding::new("cmd-k u", CloseSavedEditors, EDITORS),
        KeyBinding::new("cmd-k cmd-w", CloseAllEditors, EDITORS),
        KeyBinding::new("ctrl-tab", NextTab, EDITORS),
        KeyBinding::new("ctrl-shift-tab", PrevTab, EDITORS),
        KeyBinding::new("cmd-shift-]", NextTab, EDITORS),
        KeyBinding::new("cmd-shift-[", PrevTab, EDITORS),
        // Editor
        KeyBinding::new("cmd-s", Save, EDITOR),
        KeyBinding::new("cmd-i", InlineChat, EDITOR),
        KeyBinding::new("ctrl-g", GoToLine, EDITOR),
        KeyBinding::new("cmd-g", FindNext, EDITOR),
        KeyBinding::new("cmd-shift-g", FindPrevious, EDITOR),
        KeyBinding::new("cmd-/", ToggleComment, EDITOR),
        // Servidor de lenguaje: Cmd+clic también va a la definición.
        KeyBinding::new("f12", input::GoToDefinition, EDITOR),
        KeyBinding::new("shift-alt-f", FormatDocument, EDITOR),
        KeyBinding::new("ctrl-space", input::ShowCompletions, EDITOR),
        KeyBinding::new("cmd-d", SelectNextOccurrence, EDITOR),
        KeyBinding::new("alt-up", MoveLineUp, EDITOR),
        KeyBinding::new("alt-down", MoveLineDown, EDITOR),
        KeyBinding::new("shift-alt-up", DuplicateLineUp, EDITOR),
        KeyBinding::new("shift-alt-down", DuplicateLineDown, EDITOR),
        KeyBinding::new("cmd-shift-k", DeleteLine, EDITOR),
        KeyBinding::new("cmd-l", SelectLine, EDITOR),
        // Cmd+Enter lo trae la librería; `EditorPane` lo intercepta.
        KeyBinding::new("cmd-shift-enter", InsertLineAbove, EDITOR),
        KeyBinding::new("ctrl-j", JoinLines, EDITOR),
        KeyBinding::new("cmd-shift-l", SelectAllOccurrences, EDITOR),
        KeyBinding::new("cmd-f2", SelectAllOccurrences, EDITOR),
        KeyBinding::new("shift-alt-i", CursorsAtLineEnds, EDITOR),
        KeyBinding::new("cmd-k cmd-c", AddLineComment, EDITOR),
        KeyBinding::new("cmd-k cmd-u", RemoveLineComment, EDITOR),
        KeyBinding::new("shift-alt-a", ToggleBlockComment, EDITOR),
        KeyBinding::new("cmd-shift-\\", JumpToBracket, EDITOR),
        KeyBinding::new("ctrl-shift-cmd-right", ExpandSelection, EDITOR),
        KeyBinding::new("ctrl-shift-cmd-left", ShrinkSelection, EDITOR),
        KeyBinding::new("cmd-alt-[", Fold, EDITOR),
        KeyBinding::new("cmd-alt-]", Unfold, EDITOR),
        KeyBinding::new("cmd-k cmd-l", ToggleFold, EDITOR),
        KeyBinding::new("cmd-k cmd-0", FoldAll, EDITOR),
        KeyBinding::new("cmd-k cmd-j", UnfoldAll, EDITOR),
        KeyBinding::new("cmd-k cmd-1", FoldLevel1, EDITOR),
        KeyBinding::new("cmd-k cmd-2", FoldLevel2, EDITOR),
        KeyBinding::new("cmd-k cmd-3", FoldLevel3, EDITOR),
        KeyBinding::new("cmd-k cmd-4", FoldLevel4, EDITOR),
        KeyBinding::new("cmd-k cmd-5", FoldLevel5, EDITOR),
        KeyBinding::new("cmd-k cmd-x", TrimWhitespace, EDITOR),
        KeyBinding::new("alt-z", ToggleWordWrap, EDITOR),
        KeyBinding::new("ctrl-t", Transpose, EDITOR),
        KeyBinding::new("ctrl-o", OpenLine, EDITOR),
        // Movimiento y borrado estilo macOS (Ctrl+A y Ctrl+E ya los trae la librería).
        KeyBinding::new("ctrl-f", input::MoveRight, CODE),
        KeyBinding::new("ctrl-b", input::MoveLeft, CODE),
        KeyBinding::new("ctrl-p", input::MoveUp, CODE),
        KeyBinding::new("ctrl-n", input::MoveDown, CODE),
        KeyBinding::new("ctrl-h", input::Backspace, CODE),
        KeyBinding::new("ctrl-d", input::Delete, CODE),
        KeyBinding::new("ctrl-k", input::DeleteToEndOfLine, CODE),
        // VSCode usa Cmd+Opt+F para reemplazar; la librería lo trae en Cmd+Shift+F.
        KeyBinding::new("cmd-alt-f", input::Replace, Some("Input")),
    ]);

    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &NewWindow, cx| crate::open_workspace_window(None, cx));
    cx.on_action(|_: &UseTheme1, cx| palette::apply(0, cx));
    cx.on_action(|_: &UseTheme2, cx| palette::apply(1, cx));
    cx.on_action(|_: &UseTheme3, cx| palette::apply(2, cx));
    cx.on_action(|_: &UseTheme4, cx| palette::apply(3, cx));
    cx.on_action(|_: &ToggleGhost, cx| {
        crate::ghost::toggle();
        set_menus(cx);
        cx.refresh_windows();
    });
    cx.on_action(|_: &ToggleFormatOnSave, cx| {
        crate::format::toggle_on_save();
        set_menus(cx);
        cx.refresh_windows();
    });
    cx.on_action(|_: &NextTheme, cx| {
        let current = palette::THEMES
            .iter()
            .position(|theme| theme.name == palette::current().name)
            .unwrap_or(0);
        palette::apply((current + 1) % palette::THEMES.len(), cx);
    });
    set_menus(cx);
}

/// Barra de menús de macOS. Se vuelve a montar al cambiar de tema para mover la marca.
pub fn set_menus(cx: &mut App) {
    let active = palette::current().name;
    let use_theme: [Box<dyn Action>; 4] =
        [Box::new(UseTheme1), Box::new(UseTheme2), Box::new(UseTheme3), Box::new(UseTheme4)];
    let mut themes: Vec<MenuItem> = palette::THEMES
        .iter()
        .zip(use_theme)
        .map(|(theme, action)| MenuItem::Action {
            name: theme.name.into(),
            action,
            os_action: None,
            checked: theme.name == active,
            disabled: false,
        })
        .collect();
    themes.push(MenuItem::separator());
    themes.push(MenuItem::action("Tema siguiente", NextTheme));
    themes.push(MenuItem::action("Elegir tema…", SelectTheme));

    cx.set_menus([
        Menu::new("S-IDE").items([MenuItem::action("Salir de S-IDE", Quit)]),
        Menu::new("Archivo").items([
            MenuItem::action("Nueva ventana", NewWindow),
            MenuItem::action("Abrir proyecto…", OpenRepository),
            MenuItem::action("Ir a archivo…", OpenFile),
            MenuItem::separator(),
            MenuItem::action("Guardar", Save),
            MenuItem::action("Dar formato al documento", FormatDocument),
            MenuItem::Action {
                name: "Dar formato al guardar".into(),
                action: Box::new(ToggleFormatOnSave),
                os_action: None,
                checked: crate::format::on_save(),
                disabled: false,
            },
            MenuItem::action("Cerrar archivo", CloseEditor),
            MenuItem::action("Cerrar los demás", CloseOtherEditors),
            MenuItem::action("Cerrar los de la derecha", CloseEditorsToRight),
            MenuItem::action("Cerrar los guardados", CloseSavedEditors),
            MenuItem::action("Cerrar todos", CloseAllEditors),
            MenuItem::separator(),
            MenuItem::action("Dividir editor", SplitEditor),
            MenuItem::separator(),
            MenuItem::action("Mover archivos al proyecto…", ImportFiles),
            MenuItem::action("Copiar al Escritorio", CopyToDesktop),
        ]),
        Menu::new("Ver").items([
            MenuItem::submenu(Menu::new("Tema").items(themes)),
            MenuItem::separator(),
            MenuItem::Action {
                name: "Sugerencias fantasma de Claude".into(),
                action: Box::new(ToggleGhost),
                os_action: None,
                checked: crate::ghost::enabled(),
                disabled: false,
            },
            MenuItem::separator(),
            MenuItem::action("Paleta de comandos…", CommandPalette),
            MenuItem::action("Mostrar u ocultar la barra lateral", ToggleSidebar),
            MenuItem::action("Mostrar u ocultar las terminales", ToggleTerminalPanel),
            MenuItem::action("Terminales a la derecha o abajo", ToggleTerminalPosition),
            MenuItem::action("Control de código fuente", ShowSourceControl),
            MenuItem::action("Vista previa de Markdown", MarkdownPreview),
            MenuItem::action("Vista previa de Markdown al lado", MarkdownPreviewToSide),
            MenuItem::separator(),
            MenuItem::action("Foco en el explorador", FocusExplorer),
            MenuItem::action("Foco en la terminal", FocusTerminal),
            MenuItem::action("Foco en el editor", FocusEditor),
        ]),
        Menu::new("Terminal").items([
            MenuItem::action("Nueva terminal", NewTerminal),
            MenuItem::action("Dividir terminal", SplitTerminal),
            MenuItem::action("Nueva terminal externa", NewExternalTerminal),
            MenuItem::action("Nuevo agente…", NewAgent),
        ]),
    ]);
}

/// Comandos de la paleta (Cmd+Shift+P): nombre, atajo y acción.
pub fn commands() -> Vec<(&'static str, &'static str, Box<dyn Action>)> {
    vec![
        ("Nueva ventana", "⇧⌘N", Box::new(NewWindow)),
        ("Abrir proyecto (recientes o carpeta)…", "⌘O", Box::new(OpenRepository)),
        ("Ir a archivo…", "⌘P", Box::new(OpenFile)),
        ("Cambiar tema de color", "⌘K ⌘T", Box::new(SelectTheme)),
        ("Tema siguiente", "", Box::new(NextTheme)),
        ("Nuevo agente (rama + worktree)", "", Box::new(NewAgent)),
        ("Cerrar agente y borrar su worktree", "", Box::new(CloseAgent)),
        ("Nueva terminal", "⌃⇧`", Box::new(NewTerminal)),
        ("Nueva terminal externa", "⇧⌘C", Box::new(NewExternalTerminal)),
        ("Cerrar terminal", "⌘W", Box::new(CloseTab)),
        ("Terminal siguiente", "⌃⇥", Box::new(NextTab)),
        ("Terminal anterior", "⌃⇧⇥", Box::new(PrevTab)),
        ("Foco en la terminal", "⌃`", Box::new(FocusTerminal)),
        ("Dividir terminal", "⌘\\", Box::new(SplitTerminal)),
        ("Mostrar u ocultar las terminales", "⌘J", Box::new(ToggleTerminalPanel)),
        ("Mover las terminales a la derecha o abajo", "", Box::new(ToggleTerminalPosition)),
        ("Control de código fuente (cambios, stage, commit)", "⌃⇧G", Box::new(ShowSourceControl)),
        ("Dividir editor", "⌘\\", Box::new(SplitEditor)),
        ("Markdown: abrir vista previa", "⇧⌘V", Box::new(MarkdownPreview)),
        ("Markdown: abrir vista previa al lado", "⌘K V", Box::new(MarkdownPreviewToSide)),
        ("Mover archivos de otra carpeta al proyecto…", "", Box::new(ImportFiles)),
        ("Copiar el archivo seleccionado al Escritorio", "", Box::new(CopyToDesktop)),
        ("Copiar archivo del explorador (para pegar en Finder)", "⌘C", Box::new(ExplorerCopy)),
        ("Pegar en el explorador archivos copiados en Finder", "⌘V", Box::new(ExplorerPaste)),
        ("Foco en el grupo de editores siguiente", "⌘K ⌘→", Box::new(FocusNextGroup)),
        ("Foco en el grupo de editores anterior", "⌘K ⌘←", Box::new(FocusPreviousGroup)),
        ("Foco en el explorador de archivos", "⇧⌘E", Box::new(FocusExplorer)),
        ("Foco en el editor", "⌃1", Box::new(FocusEditor)),
        ("Mostrar u ocultar la barra de agentes", "⌘B", Box::new(ToggleSidebar)),
        ("Cerrar archivo", "⌘W", Box::new(CloseEditor)),
        ("Cerrar los demás archivos", "⌥⌘T", Box::new(CloseOtherEditors)),
        ("Cerrar los archivos de la derecha", "", Box::new(CloseEditorsToRight)),
        ("Cerrar los archivos guardados", "⌘K U", Box::new(CloseSavedEditors)),
        ("Cerrar todos los archivos", "⌘K ⌘W", Box::new(CloseAllEditors)),
        ("Guardar", "⌘S", Box::new(Save)),
        ("Dar formato al documento", "⇧⌥F", Box::new(FormatDocument)),
        ("Activar o desactivar el formato al guardar", "", Box::new(ToggleFormatOnSave)),
        ("Chat en línea con Claude", "⌘I", Box::new(InlineChat)),
        ("Activar o desactivar las sugerencias fantasma", "", Box::new(ToggleGhost)),
        ("Configurar servidores de lenguaje (autocompletado, definiciones)", "", Box::new(OpenLanguageServers)),
        ("Ir a la definición", "F12", Box::new(input::GoToDefinition)),
        ("Mostrar sugerencias de autocompletado", "⌃Space", Box::new(input::ShowCompletions)),
        ("Ir a línea…", "⌃G", Box::new(GoToLine)),
        ("Buscar", "⌘F", Box::new(input::Search)),
        ("Reemplazar", "⌥⌘F", Box::new(input::Replace)),
        ("Comentar línea", "⌘/", Box::new(ToggleComment)),
        ("Añadir siguiente coincidencia a la selección", "⌘D", Box::new(SelectNextOccurrence)),
        ("Mover línea arriba", "⌥↑", Box::new(MoveLineUp)),
        ("Mover línea abajo", "⌥↓", Box::new(MoveLineDown)),
        ("Duplicar línea arriba", "⇧⌥↑", Box::new(DuplicateLineUp)),
        ("Duplicar línea abajo", "⇧⌥↓", Box::new(DuplicateLineDown)),
        ("Borrar línea", "⇧⌘K", Box::new(DeleteLine)),
        ("Seleccionar línea", "⌘L", Box::new(SelectLine)),
        ("Insertar línea abajo", "⌘↩", Box::new(InsertLineBelow)),
        ("Insertar línea arriba", "⇧⌘↩", Box::new(InsertLineAbove)),
        ("Unir líneas", "⌃J", Box::new(JoinLines)),
        ("Seleccionar todas las coincidencias", "⇧⌘L", Box::new(SelectAllOccurrences)),
        ("Cursores al final de las líneas seleccionadas", "⇧⌥I", Box::new(CursorsAtLineEnds)),
        ("Añadir comentario de línea", "⌘K ⌘C", Box::new(AddLineComment)),
        ("Quitar comentario de línea", "⌘K ⌘U", Box::new(RemoveLineComment)),
        ("Comentario de bloque", "⇧⌥A", Box::new(ToggleBlockComment)),
        ("Ir al paréntesis pareja", "⇧⌘\\", Box::new(JumpToBracket)),
        ("Ampliar la selección", "⌃⇧⌘→", Box::new(ExpandSelection)),
        ("Reducir la selección", "⌃⇧⌘←", Box::new(ShrinkSelection)),
        ("Plegar bloque", "⌥⌘[", Box::new(Fold)),
        ("Desplegar bloque", "⌥⌘]", Box::new(Unfold)),
        ("Plegar o desplegar bloque", "⌘K ⌘L", Box::new(ToggleFold)),
        ("Plegar todo", "⌘K ⌘0", Box::new(FoldAll)),
        ("Desplegar todo", "⌘K ⌘J", Box::new(UnfoldAll)),
        ("Plegar nivel 1", "⌘K ⌘1", Box::new(FoldLevel1)),
        ("Plegar nivel 2", "⌘K ⌘2", Box::new(FoldLevel2)),
        ("Quitar espacios al final de las líneas", "⌘K ⌘X", Box::new(TrimWhitespace)),
        ("Activar o desactivar el ajuste de línea", "⌥Z", Box::new(ToggleWordWrap)),
        ("Transponer caracteres", "⌃T", Box::new(Transpose)),
        ("Partir la línea tras el cursor", "⌃O", Box::new(OpenLine)),
        ("Salir", "⌘Q", Box::new(Quit)),
    ]
}
