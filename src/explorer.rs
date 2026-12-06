//! Explorador de archivos del worktree del agente activo.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, Context, ExternalPaths, Hsla, MouseButton, MouseDownEvent, div, prelude::*, px,
};

use crate::{
    file_menu::Target,
    fsops::{self, Transfer},
    git::ChangeKind,
    icons, palette,
    transfer::DraggedEntry,
    workspace::Workspace,
};

#[derive(Debug, PartialEq)]
pub(crate) struct TreeRow {
    /// Ruta relativa al worktree.
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
}

/// Filas visibles del árbol: carpetas primero, y solo se desciende en las expandidas.
/// Una entrada terminada en `/` representa una carpeta vacía.
pub(crate) fn visible_rows(files: &[String], expanded: &HashSet<String>) -> Vec<TreeRow> {
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let mut rows = Vec::new();
    collect(&files, "", 0, expanded, &mut rows);
    rows
}

fn collect(
    files: &[&str],
    prefix: &str,
    depth: usize,
    expanded: &HashSet<String>,
    rows: &mut Vec<TreeRow>,
) {
    let mut dirs: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut leaves: Vec<&str> = Vec::new();
    for file in files {
        match file.split_once('/') {
            Some((dir, rest)) => {
                let slot = *index.entry(dir).or_insert_with(|| {
                    dirs.push((dir, Vec::new()));
                    dirs.len() - 1
                });
                // Una entrada terminada en `/` es una carpeta vacía: existe, sin hijos.
                if !rest.is_empty() {
                    dirs[slot].1.push(rest);
                }
            }
            None => leaves.push(file),
        }
    }
    dirs.sort_by_key(|(name, _)| name.to_lowercase());
    leaves.sort_by_key(|name| name.to_lowercase());

    for (name, children) in dirs {
        let path = format!("{prefix}{name}");
        let open = expanded.contains(&path);
        rows.push(TreeRow { path: path.clone(), name: name.to_string(), depth, is_dir: true });
        if open {
            collect(&children, &format!("{path}/"), depth + 1, expanded, rows);
        }
    }
    for name in leaves {
        rows.push(TreeRow {
            path: format!("{prefix}{name}"),
            name: name.to_string(),
            depth,
            is_dir: false,
        });
    }
}

/// Carpetas que hay que expandir para que `path` sea visible.
pub(crate) fn ancestors(path: &str) -> impl Iterator<Item = String> + '_ {
    path.match_indices('/').map(|(index, _)| path[..index].to_string())
}

pub(crate) fn kind_color(kind: ChangeKind) -> Hsla {
    match kind {
        ChangeKind::Added | ChangeKind::Untracked => palette::added(),
        ChangeKind::Deleted | ChangeKind::Conflicted => palette::removed(),
        ChangeKind::Modified | ChangeKind::Renamed => palette::modified(),
    }
}

impl Workspace {
    pub(crate) fn render_explorer(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.active_agent() else {
            return div().flex_1().into_any_element();
        };

        // Como en VSCode: los archivos tocados se colorean, y sus carpetas también.
        let mut changed: HashMap<&str, ChangeKind> = HashMap::new();
        let mut changed_dirs: HashSet<String> = HashSet::new();
        for change in &agent.changes.files {
            changed.insert(change.path.as_str(), change.kind);
            changed_dirs.extend(ancestors(&change.path));
        }
        let open_path = agent.active_file().map(|tab| tab.path(cx));
        let root = agent.worktree.path.clone();

        let rows: Vec<AnyElement> = visible_rows(&agent.tree_entries(), &agent.expanded)
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let selected = agent.tree_selected.as_deref() == Some(row.path.as_str());
                let is_open = !row.is_dir && open_path.as_deref() == Some(row.path.as_str());
                let kind = changed.get(row.path.as_str()).copied();
                let color = match kind {
                    Some(kind) => kind_color(kind),
                    None if row.is_dir && changed_dirs.contains(&row.path) => palette::modified(),
                    None => palette::text(),
                };
                let marker = match (row.is_dir, agent.expanded.contains(&row.path)) {
                    (true, true) => "▾",
                    (true, false) => "▸",
                    (false, _) => "",
                };
                let icon = match row.is_dir {
                    true => icons::folder_icon(&row.name, agent.expanded.contains(&row.path)),
                    false => icons::file_icon(&row.name),
                };
                let path = row.path.clone();
                let is_dir = row.is_dir;
                // Lo que se suelta sobre una carpeta va dentro; sobre un archivo, a su carpeta.
                let drop_dir = match is_dir {
                    true => path.clone(),
                    false => fsops::parent(&path).to_string(),
                };
                let dragged = DraggedEntry { root: root.clone(), path: path.clone(), is_dir };

                div()
                    .id(("tree-row", index))
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(22.0))
                    .pl(px(8.0 + row.depth as f32 * 12.0))
                    .pr_2()
                    .text_color(color)
                    .when(is_open, |el| el.bg(palette::hover_bg()))
                    .when(selected, |el| el.bg(palette::selected_bg()))
                    .hover(|el| el.bg(palette::hover_bg()))
                    .on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, window, cx| {
                            this.activate_tree_row(path.clone(), is_dir, window, cx)
                        }
                    }))
                    // Arrastrar: a otra carpeta lo mueve; fuera de la ventana (Finder, el
                    // Escritorio) deja una copia.
                    .on_drag(dragged, |entry, _, _, cx| cx.new(|_| entry.clone()))
                    .external_drag_payload(|entry: &DraggedEntry, _, _| entry.external_payload())
                    .drag_over::<DraggedEntry>(|style, _, _, _| style.bg(palette::selected_bg()))
                    .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(palette::selected_bg()))
                    .on_drop(cx.listener({
                        let dir = drop_dir.clone();
                        move |this, entry: &DraggedEntry, _, cx| {
                            cx.stop_propagation();
                            this.move_entry(entry.path.clone(), dir.clone(), cx)
                        }
                    }))
                    .on_drop(cx.listener({
                        let dir = drop_dir.clone();
                        move |this, paths: &ExternalPaths, _, cx| {
                            cx.stop_propagation();
                            this.import_paths(paths.paths().to_vec(), dir.clone(), Transfer::Move, cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            let target = match is_dir {
                                true => Target::Dir(path.clone()),
                                false => Target::File(path.clone()),
                            };
                            this.open_context_menu(event.position, target, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(12.0))
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(marker),
                    )
                    .child(icons::icon(icon))
                    .child(div().flex_1().min_w_0().truncate().child(row.name))
                    .children(kind.map(|kind| {
                        div().flex_none().text_xs().child(kind.letter())
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .key_context("Explorer")
            .track_focus(&self.explorer_focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("tree")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.tree_scroll)
                    // Soltar en el hueco bajo los archivos: a la raíz del proyecto.
                    .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(palette::hover_bg()))
                    .drag_over::<DraggedEntry>(|style, _, _, _| style.bg(palette::hover_bg()))
                    .on_drop(cx.listener(|this, entry: &DraggedEntry, _, cx| {
                        this.move_entry(entry.path.clone(), String::new(), cx)
                    }))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        this.import_paths(paths.paths().to_vec(), String::new(), Transfer::Move, cx)
                    }))
                    // Clic derecho en el hueco bajo los archivos: la raíz del proyecto.
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.open_context_menu(event.position, Target::Root, cx)
                        }),
                    )
                    .children(rows),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<String> {
        ["README.md", "src/main.rs", "src/terminal/view.rs", "src/git.rs", "Cargo.toml", "docs/a.md"]
            .map(String::from)
            .to_vec()
    }

    fn names(rows: &[TreeRow]) -> Vec<String> {
        rows.iter().map(|row| format!("{}{}", "  ".repeat(row.depth), row.name)).collect()
    }

    #[test]
    fn collapsed_tree_lists_folders_first() {
        let rows = visible_rows(&files(), &HashSet::new());
        assert_eq!(names(&rows), ["docs", "src", "Cargo.toml", "README.md"]);
        assert!(rows[0].is_dir && !rows[2].is_dir);
    }

    #[test]
    fn descends_only_into_expanded_folders() {
        let expanded = HashSet::from(["src".to_string()]);
        let rows = visible_rows(&files(), &expanded);
        assert_eq!(
            names(&rows),
            ["docs", "src", "  terminal", "  git.rs", "  main.rs", "Cargo.toml", "README.md"]
        );
        assert_eq!(rows[2].path, "src/terminal");
        assert_eq!(rows[3].path, "src/git.rs");

        let expanded = HashSet::from(["src".to_string(), "src/terminal".to_string()]);
        let rows = visible_rows(&files(), &expanded);
        assert_eq!(rows[3].path, "src/terminal/view.rs");
        assert_eq!(rows[3].depth, 2);
    }

    #[test]
    fn shows_empty_folders_marked_with_a_trailing_slash() {
        let mut entries = files();
        entries.push("src/vacia/".to_string());
        entries.push("nueva/".to_string());
        let expanded = HashSet::from(["src".to_string(), "src/vacia".to_string()]);
        let rows = visible_rows(&entries, &expanded);
        assert_eq!(
            names(&rows),
            ["docs", "nueva", "src", "  terminal", "  vacia", "  git.rs", "  main.rs", "Cargo.toml", "README.md"]
        );
        assert!(rows[4].is_dir && rows[4].path == "src/vacia");
    }

    #[test]
    fn lists_ancestor_folders() {
        let dirs: Vec<String> = ancestors("src/terminal/view.rs").collect();
        assert_eq!(dirs, ["src", "src/terminal"]);
        assert_eq!(ancestors("main.rs").count(), 0);
    }
}
