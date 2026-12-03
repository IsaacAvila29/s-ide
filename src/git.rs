//! Envoltura del CLI de git: worktrees, estado y diffs. Sin interfaz.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};

/// Un worktree del repositorio; cada agente trabaja en uno.
#[derive(Clone, Debug, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    /// Nombre corto de la rama, o `None` con HEAD suelto.
    pub branch: Option<String>,
    /// El worktree principal (donde vive `.git`); no se puede borrar.
    pub is_main: bool,
}

impl Worktree {
    pub fn name(&self) -> String {
        self.branch.clone().unwrap_or_else(|| {
            self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

impl ChangeKind {
    pub fn letter(self) -> &'static str {
        match self {
            ChangeKind::Modified => "M",
            ChangeKind::Added => "A",
            ChangeKind::Deleted => "D",
            ChangeKind::Renamed => "R",
            ChangeKind::Untracked => "U",
            ChangeKind::Conflicted => "!",
        }
    }
}

/// Un archivo que el agente tocó respecto a la rama base.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Ruta relativa a la raíz del worktree.
    pub path: String,
    pub kind: ChangeKind,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub files: Vec<Change>,
}

impl Changes {
    pub fn added(&self) -> usize {
        self.files.iter().map(|f| f.added).sum()
    }

    pub fn removed(&self) -> usize {
        self.files.iter().map(|f| f.removed).sum()
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .context("no se pudo ejecutar git")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Raíz del worktree principal del repositorio que contiene `dir`.
pub fn main_worktree(dir: &Path) -> Result<PathBuf> {
    let worktrees = list_worktrees(dir)?;
    worktrees
        .into_iter()
        .find(|w| w.is_main)
        .map(|w| w.path)
        .context("el repositorio no tiene worktree principal")
}

pub fn list_worktrees(dir: &Path) -> Result<Vec<Worktree>> {
    Ok(parse_worktrees(&git(dir, &["worktree", "list", "--porcelain"])?))
}

/// Interpreta `git worktree list --porcelain`. El primero es siempre el principal.
fn parse_worktrees(output: &str) -> Vec<Worktree> {
    let mut worktrees = Vec::new();
    for block in output.split("\n\n") {
        let mut path = None;
        let mut branch = None;
        let mut bare = false;
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(rest));
            } else if let Some(rest) = line.strip_prefix("branch ") {
                branch = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_string());
            } else if line == "bare" {
                bare = true;
            }
        }
        if let (Some(path), false) = (path, bare) {
            let is_main = worktrees.is_empty();
            worktrees.push(Worktree { path, branch, is_main });
        }
    }
    worktrees
}

/// Convierte el nombre que escribió el usuario en un nombre de rama válido.
pub fn branch_name(input: &str) -> Option<String> {
    let mut name = String::new();
    for ch in input.trim().chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/') {
            name.push(ch);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_matches(|c| matches!(c, '-' | '.' | '/')).to_string();
    (!name.is_empty() && !name.contains("..") && !name.contains("//")).then_some(name)
}

/// Carpeta donde vive el worktree de una rama: junto al repo, en `<repo>-worktrees/`.
pub fn worktree_path(main: &Path, branch: &str) -> PathBuf {
    let repo = main.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = main.parent().unwrap_or(main);
    parent.join(format!("{repo}-worktrees")).join(branch.replace('/', "-"))
}

/// Crea rama + worktree para un agente nuevo, partiendo del HEAD del principal.
pub fn add_worktree(main: &Path, branch: &str) -> Result<Worktree> {
    let path = worktree_path(main, branch);
    if path.exists() {
        bail!("ya existe la carpeta {}", path.display());
    }
    let path_arg = path.to_string_lossy();
    git(main, &["worktree", "add", "-b", branch, &path_arg])?;
    Ok(Worktree { path, branch: Some(branch.to_string()), is_main: false })
}

/// ¿Tiene el worktree cambios sin commit (incluidos archivos sin seguimiento)?
pub fn is_dirty(worktree: &Path) -> Result<bool> {
    Ok(!git(worktree, &["status", "--porcelain"])?.trim().is_empty())
}

/// Borra el worktree. Con `force` se pierden los cambios sin commit. La rama se conserva.
pub fn remove_worktree(main: &Path, worktree: &Path, force: bool) -> Result<()> {
    let path_arg = worktree.to_string_lossy();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&path_arg);
    git(main, &args)?;
    Ok(())
}

/// Commit contra el que se comparan los cambios del agente: el punto donde su rama se
/// separó de la del worktree principal. En el principal, o si no hay ancestro común,
/// es HEAD (solo cambios sin commit).
pub fn base_commit(main: &Path, worktree: &Worktree) -> String {
    if worktree.is_main {
        return "HEAD".to_string();
    }
    let main_head = git(main, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string());
    match main_head {
        Ok(main_head) => git(&worktree.path, &["merge-base", "HEAD", &main_head])
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "HEAD".to_string()),
        Err(_) => "HEAD".to_string(),
    }
}

/// Archivos cambiados respecto a `base`: commits de la rama + cambios sin commit +
/// archivos nuevos sin seguimiento.
pub fn changes(worktree: &Path, base: &str) -> Result<Changes> {
    let numstat = git(worktree, &["diff", "--numstat", "-z", "-M", base])?;
    let status = git(worktree, &["diff", "--name-status", "-z", "-M", base])?;
    let untracked =
        git(worktree, &["ls-files", "--others", "--exclude-standard", "-z"]).unwrap_or_default();

    let mut files = parse_tracked(&numstat, &status);
    for path in untracked.split('\0').filter(|p| !p.is_empty()) {
        let added = std::fs::read(worktree.join(path))
            .map(|bytes| count_lines(&bytes))
            .unwrap_or(0);
        files.push(Change { path: path.to_string(), kind: ChangeKind::Untracked, added, removed: 0 });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Changes { files })
}

fn count_lines(bytes: &[u8]) -> usize {
    if bytes.contains(&0) {
        return 0; // binario
    }
    let newlines = bytes.iter().filter(|b| **b == b'\n').count();
    newlines + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"))
}

/// Combina `--numstat -z` (líneas) con `--name-status -z` (tipo de cambio).
fn parse_tracked(numstat: &str, name_status: &str) -> Vec<Change> {
    let mut kinds = std::collections::HashMap::new();
    let mut fields = name_status.split('\0').filter(|f| !f.is_empty());
    while let Some(status) = fields.next() {
        let kind = match status.chars().next() {
            Some('A') => ChangeKind::Added,
            Some('D') => ChangeKind::Deleted,
            Some('R') | Some('C') => ChangeKind::Renamed,
            Some('U') => ChangeKind::Conflicted,
            _ => ChangeKind::Modified,
        };
        // Los renombrados traen ruta vieja y ruta nueva; interesa la nueva.
        if kind == ChangeKind::Renamed {
            fields.next();
        }
        if let Some(path) = fields.next() {
            kinds.insert(path.to_string(), kind);
        }
    }

    let mut changes = Vec::new();
    let mut fields = numstat.split('\0');
    while let Some(entry) = fields.next() {
        let mut parts = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // Con renombrados la ruta viene vacía y le siguen dos campos: vieja y nueva.
        let path = if path.is_empty() {
            fields.next();
            fields.next().unwrap_or_default().to_string()
        } else {
            path.to_string()
        };
        if path.is_empty() {
            continue;
        }
        let kind = kinds.get(&path).copied().unwrap_or(ChangeKind::Modified);
        changes.push(Change {
            path,
            kind,
            // Los binarios reportan "-".
            added: added.parse().unwrap_or(0),
            removed: removed.parse().unwrap_or(0),
        });
    }
    changes
}

/// Repositorio de GitHub al que apunta el remoto `origin`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GithubRemote {
    /// `usuario/repositorio`.
    pub slug: String,
    pub url: String,
}

/// Estado de la rama de un worktree, para la barra de estado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BranchInfo {
    /// `None` con HEAD suelto.
    pub branch: Option<String>,
    /// Rama remota que sigue (p. ej. `origin/main`); `None` si no está publicada.
    pub upstream: Option<String>,
    /// Commits locales que faltan por subir, y remotos que faltan por bajar.
    pub ahead: usize,
    pub behind: usize,
    pub github: Option<GithubRemote>,
}

pub fn branch_info(worktree: &Path) -> BranchInfo {
    let mut info = git(worktree, &["status", "--porcelain=v2", "--branch", "--untracked-files=no"])
        .map(|status| parse_branch_status(&status))
        .unwrap_or_default();
    info.github = git(worktree, &["remote", "get-url", "origin"])
        .ok()
        .and_then(|url| parse_github_remote(url.trim()));
    info
}

/// Interpreta las líneas `# branch.*` de `git status --porcelain=v2 --branch`.
fn parse_branch_status(status: &str) -> BranchInfo {
    let mut info = BranchInfo::default();
    for line in status.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            info.branch = (head != "(detached)").then(|| head.to_string());
        } else if let Some(upstream) = line.strip_prefix("# branch.upstream ") {
            info.upstream = Some(upstream.to_string());
        } else if let Some(counts) = line.strip_prefix("# branch.ab ") {
            for count in counts.split_whitespace() {
                if let Some(ahead) = count.strip_prefix('+') {
                    info.ahead = ahead.parse().unwrap_or(0);
                } else if let Some(behind) = count.strip_prefix('-') {
                    info.behind = behind.parse().unwrap_or(0);
                }
            }
        }
    }
    info
}

/// Reconoce las formas habituales de la URL de un remoto de GitHub (SSH y HTTPS).
fn parse_github_remote(url: &str) -> Option<GithubRemote> {
    let path = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.strip_prefix("http://github.com/"))?;
    let slug = path.trim_end_matches('/').trim_end_matches(".git");
    let (owner, repository) = slug.split_once('/')?;
    if owner.is_empty() || repository.is_empty() || repository.contains('/') {
        return None;
    }
    Some(GithubRemote { slug: slug.to_string(), url: format!("https://github.com/{slug}") })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PullRequestState {
    Draft,
    Open,
    Merged,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub state: PullRequestState,
    pub url: String,
}

/// Pull request de la rama actual, preguntando a GitHub con el CLI `gh` del usuario.
/// `None` si no hay PR, no hay `gh`, o no hay sesión o red.
pub fn pull_request(worktree: &Path) -> Option<PullRequest> {
    let gh = crate::claude::find_binary("gh", None)?;
    let output = Command::new(gh)
        .current_dir(worktree)
        .args(["pr", "view", "--json", "number,title,state,isDraft,url"])
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .output()
        .ok()?;
    output.status.success().then(|| parse_pull_request(&String::from_utf8_lossy(&output.stdout)))?
}

fn parse_pull_request(json: &str) -> Option<PullRequest> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let state = match (value["state"].as_str()?, value["isDraft"].as_bool().unwrap_or(false)) {
        ("OPEN", true) => PullRequestState::Draft,
        ("OPEN", false) => PullRequestState::Open,
        ("MERGED", _) => PullRequestState::Merged,
        _ => PullRequestState::Closed,
    };
    Some(PullRequest {
        number: value["number"].as_u64()?,
        title: value["title"].as_str().unwrap_or_default().to_string(),
        state,
        url: value["url"].as_str().unwrap_or_default().to_string(),
    })
}

/// ¿Está `dir` dentro de un repositorio git?
pub fn is_repository(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--git-dir"]).is_ok()
}

const SKIPPED_DIRS: [&str; 6] = [".git", "node_modules", "target", "dist", "build", ".venv"];
const MAX_WALKED_FILES: usize = 20_000;

/// Archivos de una carpeta que no es repositorio git: recorrido simple, sin las carpetas
/// de dependencias y compilados más comunes.
pub fn walk_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                let name = entry.file_name();
                if !SKIPPED_DIRS.iter().any(|skipped| name == *skipped) {
                    pending.push(path);
                }
            } else if kind.is_file() {
                if let Ok(relative) = path.strip_prefix(root) {
                    files.push(relative.to_string_lossy().into_owned());
                }
                if files.len() >= MAX_WALKED_FILES {
                    files.sort();
                    return files;
                }
            }
        }
    }
    files.sort();
    files
}

/// Archivos de `dir`: los que git no ignora si es un repositorio, o todos si no lo es.
pub fn project_files(dir: &Path, is_repository: bool) -> Vec<String> {
    match is_repository {
        true => list_files(dir).unwrap_or_default(),
        false => walk_files(dir),
    }
}

/// Archivos `.env`, `.env.local`, etc. que git ignora. Las carpetas ignoradas enteras
/// (`node_modules`, `target`…) salen colapsadas y no se recorren.
fn ignored_env_files(worktree: &Path) -> Vec<String> {
    let output = git(
        worktree,
        &["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"],
    )
    .unwrap_or_default();
    output
        .split('\0')
        .filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);
            name == ".env" || name.starts_with(".env.")
        })
        .map(str::to_string)
        .collect()
}

/// Archivos del worktree (con seguimiento o nuevos, sin los ignorados salvo los `.env`),
/// para el explorador y "abrir archivo".
pub fn list_files(worktree: &Path) -> Result<Vec<String>> {
    let output =
        git(worktree, &["ls-files", "--cached", "--others", "--exclude-standard", "-z"])?;
    // Los borrados sin commit siguen en el índice, pero ya no se pueden abrir.
    let deleted = git(worktree, &["ls-files", "--deleted", "-z"]).unwrap_or_default();
    let deleted: std::collections::HashSet<&str> = deleted.split('\0').collect();
    let mut files: Vec<String> = output
        .split('\0')
        .filter(|path| !path.is_empty() && !deleted.contains(path))
        .map(str::to_string)
        .collect();
    files.extend(ignored_env_files(worktree));
    files.sort();
    files.dedup();
    Ok(files)
}

// ---------------------------------------------------------------- control de código fuente

/// Estado de un archivo frente al índice y a HEAD, como lo muestra el panel de cambios.
#[derive(Clone, Debug, PartialEq)]
pub struct FileStatus {
    pub path: String,
    /// Cambio ya añadido al índice (en stage).
    pub staged: Option<ChangeKind>,
    /// Cambio en la carpeta de trabajo, aún sin añadir.
    pub unstaged: Option<ChangeKind>,
}

fn status_kind(code: char) -> Option<ChangeKind> {
    match code {
        'M' | 'T' => Some(ChangeKind::Modified),
        'A' => Some(ChangeKind::Added),
        'D' => Some(ChangeKind::Deleted),
        'R' | 'C' => Some(ChangeKind::Renamed),
        'U' => Some(ChangeKind::Conflicted),
        _ => None,
    }
}

/// Estado de la carpeta de trabajo, archivo por archivo.
pub fn status(worktree: &Path) -> Result<Vec<FileStatus>> {
    Ok(parse_status(&git(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=all"])?))
}

/// Interpreta `git status --porcelain=v1 -z`.
fn parse_status(output: &str) -> Vec<FileStatus> {
    let mut files = Vec::new();
    let mut fields = output.split('\0');
    while let Some(entry) = fields.next() {
        let mut chars = entry.chars();
        let (Some(x), Some(y)) = (chars.next(), chars.next()) else { continue };
        let Some(path) = entry.get(3..).filter(|path| !path.is_empty()) else { continue };
        // Renombrados y copiados traen después la ruta de origen.
        if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            fields.next();
        }
        let (staged, unstaged) = match (x, y) {
            ('!', _) => continue,
            ('?', _) => (None, Some(ChangeKind::Untracked)),
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => (None, Some(ChangeKind::Conflicted)),
            (x, y) => (status_kind(x), status_kind(y)),
        };
        files.push(FileStatus { path: path.to_string(), staged, unstaged });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// Añade archivos al índice (también sus borrados).
pub fn stage(worktree: &Path, paths: &[String]) -> Result<()> {
    let mut args = vec!["add", "-A", "--"];
    args.extend(paths.iter().map(String::as_str));
    git(worktree, &args).map(|_| ())
}

/// Saca archivos del índice sin tocar la carpeta de trabajo.
pub fn unstage(worktree: &Path, paths: &[String]) -> Result<()> {
    let mut args = vec!["reset", "-q", "--"];
    args.extend(paths.iter().map(String::as_str));
    match git(worktree, &args) {
        Ok(_) => Ok(()),
        // Sin ningún commit todavía no hay HEAD al que volver.
        Err(_) => {
            let mut args = vec!["rm", "--cached", "-r", "-q", "--"];
            args.extend(paths.iter().map(String::as_str));
            git(worktree, &args).map(|_| ())
        }
    }
}

/// Descarta los cambios sin stage de un archivo con seguimiento.
pub fn discard(worktree: &Path, path: &str) -> Result<()> {
    git(worktree, &["checkout", "--", path]).map(|_| ())
}

/// Hace commit de lo que hay en stage. Si no hay nada, añade antes todos los cambios
/// (como el "commit inteligente" de VSCode).
pub fn commit(worktree: &Path, message: &str, stage_all: bool) -> Result<()> {
    if stage_all {
        git(worktree, &["add", "-A"])?;
    }
    git(worktree, &["commit", "-q", "-m", message]).map(|_| ())
}

/// Baja y sube los commits de la rama. Sin rama remota, la publica en `origin`.
pub fn sync(worktree: &Path, has_upstream: bool) -> Result<()> {
    let run = |args: &[&str]| -> Result<()> {
        let output = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .context("no se pudo ejecutar git")?;
        if !output.status.success() {
            bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(())
    };
    if has_upstream {
        run(&["pull", "--ff-only", "-q"])?;
        run(&["push", "-q"])
    } else {
        run(&["push", "-q", "-u", "origin", "HEAD"])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
    /// Cabecera de bloque `@@ … @@`.
    Hunk,
    /// Avisos de git (binario, sin salto de línea final…).
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}

/// Diferencias de un archivo: las de stage (índice contra HEAD) o las de la carpeta de
/// trabajo (contra el índice). Un archivo sin seguimiento sale entero como añadido.
pub fn file_diff(worktree: &Path, path: &str, staged: bool, untracked: bool) -> Result<Vec<DiffLine>> {
    if untracked {
        let bytes = std::fs::read(worktree.join(path)).context("no se pudo leer el archivo")?;
        if bytes.contains(&0) {
            return Ok(vec![note("Archivo binario nuevo")]);
        }
        return Ok(String::from_utf8_lossy(&bytes)
            .lines()
            .enumerate()
            .map(|(index, line)| DiffLine {
                kind: DiffLineKind::Added,
                old: None,
                new: Some(index + 1),
                text: line.to_string(),
            })
            .collect());
    }
    let mut args = vec!["diff", "--no-color", "--no-ext-diff"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--", path]);
    let lines = parse_diff(&git(worktree, &args)?);
    Ok(if lines.is_empty() { vec![note("Sin diferencias")] } else { lines })
}

fn note(text: &str) -> DiffLine {
    DiffLine { kind: DiffLineKind::Note, old: None, new: None, text: text.to_string() }
}

/// Interpreta un diff unificado, numerando las líneas de cada lado.
fn parse_diff(diff: &str) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let (mut old, mut new) = (0usize, 0usize);
    let mut in_hunk = false;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("@@") {
            // @@ -a,b +c,d @@ contexto
            let mut parts = rest.split_whitespace();
            let start = |part: Option<&str>, sign: char| {
                part.and_then(|p| p.strip_prefix(sign))
                    .and_then(|p| p.split(',').next())
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(1)
            };
            old = start(parts.next(), '-');
            new = start(parts.next(), '+');
            in_hunk = true;
            lines.push(DiffLine { kind: DiffLineKind::Hunk, old: None, new: None, text: line.to_string() });
        } else if !in_hunk {
            if line.starts_with("Binary files") {
                lines.push(note("Archivo binario modificado"));
            }
        } else if let Some(text) = line.strip_prefix('+') {
            lines.push(DiffLine { kind: DiffLineKind::Added, old: None, new: Some(new), text: text.into() });
            new += 1;
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(DiffLine { kind: DiffLineKind::Removed, old: Some(old), new: None, text: text.into() });
            old += 1;
        } else if let Some(text) = line.strip_prefix('\\') {
            lines.push(note(text.trim()));
        } else if line.starts_with("diff --git") {
            in_hunk = false;
        } else {
            let text = line.strip_prefix(' ').unwrap_or(line);
            lines.push(DiffLine { kind: DiffLineKind::Context, old: Some(old), new: Some(new), text: text.into() });
            old += 1;
            new += 1;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRepo {
        root: PathBuf,
        main: PathBuf,
    }

    impl TempRepo {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("s-ide-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let main = root.join("repo");
            std::fs::create_dir_all(&main).unwrap();
            // Ruta canónica: git reporta /private/var/... en macOS.
            let main = main.canonicalize().unwrap();
            let root = main.parent().unwrap().to_path_buf();
            let repo = Self { root, main };
            repo.run(&repo.main, &["init", "-q", "-b", "main"]);
            repo.run(&repo.main, &["config", "user.email", "test@example.com"]);
            repo.run(&repo.main, &["config", "user.name", "Test"]);
            std::fs::write(repo.main.join("a.txt"), "uno\ndos\ntres\n").unwrap();
            std::fs::write(repo.main.join("b.txt"), "b\n").unwrap();
            repo.run(&repo.main, &["add", "."]);
            repo.run(&repo.main, &["commit", "-q", "-m", "inicial"]);
            repo
        }

        fn run(&self, dir: &Path, args: &[&str]) {
            git(dir, args).unwrap();
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn parses_porcelain_worktree_list() {
        let output = "worktree /r/repo\nHEAD abc\nbranch refs/heads/main\n\n\
                      worktree /r/wt/fix\nHEAD def\nbranch refs/heads/fix/tabs\n\n\
                      worktree /r/wt/suelto\nHEAD 123\ndetached\n";
        let worktrees = parse_worktrees(output);
        assert_eq!(worktrees.len(), 3);
        assert!(worktrees[0].is_main);
        assert_eq!(worktrees[1].branch.as_deref(), Some("fix/tabs"));
        assert!(!worktrees[1].is_main);
        assert_eq!(worktrees[2].branch, None);
        assert_eq!(worktrees[2].name(), "suelto");
    }

    #[test]
    fn sanitizes_branch_names() {
        assert_eq!(branch_name("  api auth  ").as_deref(), Some("api-auth"));
        assert_eq!(branch_name("fix/tabs").as_deref(), Some("fix/tabs"));
        assert_eq!(branch_name("¿qué?").as_deref(), Some("qué"));
        assert_eq!(branch_name("   "), None);
        assert_eq!(branch_name("--"), None);
    }

    #[test]
    fn parses_numstat_with_renames_and_binaries() {
        let numstat = "3\t1\tsrc/a.rs\0-\t-\timg.png\x002\t0\t\0old.rs\0new.rs\0";
        let status = "M\0src/a.rs\0A\0img.png\0R090\0old.rs\0new.rs\0";
        let changes = parse_tracked(numstat, status);
        assert_eq!(
            changes,
            vec![
                Change { path: "src/a.rs".into(), kind: ChangeKind::Modified, added: 3, removed: 1 },
                Change { path: "img.png".into(), kind: ChangeKind::Added, added: 0, removed: 0 },
                Change { path: "new.rs".into(), kind: ChangeKind::Renamed, added: 2, removed: 0 },
            ]
        );
    }

    #[test]
    fn worktree_lifecycle_and_isolated_changes() {
        let repo = TempRepo::new("lifecycle");

        let agent = add_worktree(&repo.main, "api-auth").unwrap();
        assert_eq!(agent.path, repo.root.join("repo-worktrees").join("api-auth"));
        let listed = list_worktrees(&repo.main).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed[0].is_main);
        assert_eq!(listed[1].branch.as_deref(), Some("api-auth"));
        assert_eq!(main_worktree(&agent.path).unwrap(), repo.main);

        // Un commit, un cambio sin commit, un borrado y un archivo nuevo en el agente.
        std::fs::write(agent.path.join("a.txt"), "uno\nDOS\ntres\ncuatro\n").unwrap();
        repo.run(&agent.path, &["commit", "-q", "-am", "cambia a"]);
        std::fs::remove_file(agent.path.join("b.txt")).unwrap();
        std::fs::write(agent.path.join("nuevo.txt"), "x\ny").unwrap();

        // El principal avanza después: no debe contar como cambio del agente.
        std::fs::write(repo.main.join("c.txt"), "c\n").unwrap();
        repo.run(&repo.main, &["add", "."]);
        repo.run(&repo.main, &["commit", "-q", "-m", "avanza main"]);

        let base = base_commit(&repo.main, &agent);
        let changes = changes(&agent.path, &base).unwrap();
        assert_eq!(
            changes.files,
            vec![
                Change { path: "a.txt".into(), kind: ChangeKind::Modified, added: 2, removed: 1 },
                Change { path: "b.txt".into(), kind: ChangeKind::Deleted, added: 0, removed: 1 },
                Change { path: "nuevo.txt".into(), kind: ChangeKind::Untracked, added: 2, removed: 0 },
            ]
        );
        assert_eq!((changes.added(), changes.removed()), (4, 2));

        // Los cambios del agente no aparecen en el principal.
        let main = listed[0].clone();
        assert!(super::changes(&repo.main, &base_commit(&repo.main, &main)).unwrap().files.is_empty());

        let files = list_files(&agent.path).unwrap();
        assert_eq!(files, vec!["a.txt", "nuevo.txt"]);

        // Con cambios sin commit, borrar exige `force`.
        assert!(is_dirty(&agent.path).unwrap());
        assert!(remove_worktree(&repo.main, &agent.path, false).is_err());
        remove_worktree(&repo.main, &agent.path, true).unwrap();
        assert_eq!(list_worktrees(&repo.main).unwrap().len(), 1);
    }

    #[test]
    fn lists_ignored_env_files_but_not_other_ignored_ones() {
        let dir = std::env::temp_dir().join(format!("side-env-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules/dep")).unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        for (path, text) in [
            (".gitignore", ".env*\nsecreto.txt\nnode_modules/\n"),
            (".env", ""),
            ("app/main.rs", ""),
            ("app/.env.local", ""),
            ("secreto.txt", ""),
            ("node_modules/dep/.env", ""),
        ] {
            std::fs::write(dir.join(path), text).unwrap();
        }

        assert_eq!(
            list_files(&dir).unwrap(),
            [".env", ".gitignore", "app/.env.local", "app/main.rs"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_branch_status_headers() {
        let status = "# branch.oid abc\n# branch.head feature/x\n# branch.upstream origin/feature/x\n\
                      # branch.ab +3 -1\n1 .M N... 100644 100644 100644 a b src/a.rs\n";
        let info = parse_branch_status(status);
        assert_eq!(info.branch.as_deref(), Some("feature/x"));
        assert_eq!(info.upstream.as_deref(), Some("origin/feature/x"));
        assert_eq!((info.ahead, info.behind), (3, 1));

        let unpublished = parse_branch_status("# branch.oid abc\n# branch.head nueva\n");
        assert_eq!(unpublished.upstream, None);
        assert_eq!((unpublished.ahead, unpublished.behind), (0, 0));
        assert_eq!(parse_branch_status("# branch.head (detached)\n").branch, None);
    }

    #[test]
    fn recognizes_github_remotes() {
        let expected = Some(GithubRemote {
            slug: "octo/taller".into(),
            url: "https://github.com/octo/taller".into(),
        });
        assert_eq!(parse_github_remote("git@github.com:octo/taller.git"), expected);
        assert_eq!(parse_github_remote("https://github.com/octo/taller"), expected);
        assert_eq!(parse_github_remote("ssh://git@github.com/octo/taller.git"), expected);
        assert_eq!(parse_github_remote("git@gitlab.com:octo/taller.git"), None);
        assert_eq!(parse_github_remote("https://github.com/octo"), None);
    }

    #[test]
    fn parses_pull_requests_from_gh() {
        let json = r#"{"isDraft":true,"number":42,"state":"OPEN","title":"Añade temas","url":"https://github.com/octo/taller/pull/42"}"#;
        let pull = parse_pull_request(json).unwrap();
        assert_eq!((pull.number, pull.state), (42, PullRequestState::Draft));
        assert_eq!(pull.title, "Añade temas");
        let merged = parse_pull_request(r#"{"number":7,"state":"MERGED","isDraft":false}"#).unwrap();
        assert_eq!(merged.state, PullRequestState::Merged);
        assert_eq!(parse_pull_request("no hay pull request"), None);
    }

    #[test]
    fn reads_branch_info_from_a_real_repository() {
        let repo = TempRepo::new("branch-info");
        let info = branch_info(&repo.main);
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert_eq!(info.upstream, None);
        assert_eq!(info.github, None);
        repo.run(&repo.main, &["remote", "add", "origin", "git@github.com:octo/taller.git"]);
        assert_eq!(branch_info(&repo.main).github.unwrap().slug, "octo/taller");
    }

    #[test]
    fn walks_plain_folders_skipping_dependencies() {
        let root = std::env::temp_dir().join(format!("s-ide-test-{}-walk", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("src/deep/a.rs"), "").unwrap();
        std::fs::write(root.join("notas.md"), "").unwrap();
        std::fs::write(root.join("node_modules/pkg/index.js"), "").unwrap();

        assert!(!is_repository(&root));
        assert_eq!(walk_files(&root), ["notas.md", "src/deep/a.rs"]);
        assert_eq!(project_files(&root, false), ["notas.md", "src/deep/a.rs"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn refuses_to_reuse_an_existing_folder() {
        let repo = TempRepo::new("existing");
        std::fs::create_dir_all(worktree_path(&repo.main, "ocupada")).unwrap();
        assert!(add_worktree(&repo.main, "ocupada").is_err());
    }

    #[test]
    fn parses_porcelain_status() {
        let output = "M  src/a.rs\0 M b.rs\0MM c.rs\0?? nuevo.txt\0R  nuevo.rs\0viejo.rs\0UU d.rs\0!! ignorado\0";
        let files = parse_status(output);
        let get = |path: &str| files.iter().find(|f| f.path == path).cloned().unwrap();
        assert_eq!(files.len(), 6);
        assert_eq!(get("src/a.rs").staged, Some(ChangeKind::Modified));
        assert_eq!(get("src/a.rs").unstaged, None);
        assert_eq!(get("b.rs").staged, None);
        assert_eq!(get("b.rs").unstaged, Some(ChangeKind::Modified));
        assert_eq!((get("c.rs").staged.is_some(), get("c.rs").unstaged.is_some()), (true, true));
        assert_eq!(get("nuevo.txt").unstaged, Some(ChangeKind::Untracked));
        assert_eq!(get("nuevo.rs").staged, Some(ChangeKind::Renamed));
        assert_eq!(get("d.rs").unstaged, Some(ChangeKind::Conflicted));
    }

    #[test]
    fn parses_unified_diffs_with_line_numbers() {
        let diff = "diff --git a/a.txt b/a.txt\nindex 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n\
                    @@ -1,3 +1,3 @@\n uno\n-dos\n+DOS\n tres\n\\ No newline at end of file\n";
        let lines = parse_diff(diff);
        let kinds: Vec<DiffLineKind> = lines.iter().map(|l| l.kind).collect();
        use DiffLineKind::*;
        assert_eq!(kinds, [Hunk, Context, Removed, Added, Context, Note]);
        assert_eq!((lines[2].old, lines[2].new), (Some(2), None));
        assert_eq!((lines[3].old, lines[3].new), (None, Some(2)));
        assert_eq!((lines[4].old, lines[4].new), (Some(3), Some(3)));
        assert_eq!(lines[3].text, "DOS");
    }

    #[test]
    fn stages_unstages_discards_and_commits() {
        let repo = TempRepo::new("scm");
        std::fs::write(repo.main.join("a.txt"), "cambiado\n").unwrap();
        std::fs::write(repo.main.join("b.txt"), "b2\n").unwrap();
        std::fs::write(repo.main.join("nuevo.txt"), "n\n").unwrap();

        stage(&repo.main, &["a.txt".into()]).unwrap();
        let files = status(&repo.main).unwrap();
        assert_eq!(files.iter().find(|f| f.path == "a.txt").unwrap().staged, Some(ChangeKind::Modified));
        assert!(file_diff(&repo.main, "a.txt", true, false).unwrap().iter().any(|l| l.text == "cambiado"));

        unstage(&repo.main, &["a.txt".into()]).unwrap();
        assert_eq!(status(&repo.main).unwrap().iter().find(|f| f.path == "a.txt").unwrap().staged, None);

        discard(&repo.main, "b.txt").unwrap();
        assert_eq!(std::fs::read_to_string(repo.main.join("b.txt")).unwrap(), "b\n");

        commit(&repo.main, "todo", true).unwrap();
        assert!(status(&repo.main).unwrap().is_empty());
    }
}
