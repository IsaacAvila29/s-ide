//! Iconos de archivos y carpetas, al estilo de Material Icon Theme.
//!
//! Los SVG viven en `assets/icons/` (los genera `scripts/gen-icons.py`) y van embebidos
//! en el binario. Se pintan con `img()` y no con `svg()`, porque `svg()` usa el SVG como
//! máscara de un solo color y estos iconos son multicolor.

use std::{collections::HashMap, sync::Arc, sync::LazyLock};

use gpui::{Image, ImageFormat, IntoElement, Styled, img, px};

macro_rules! embed {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/", $name, ".svg")))),*]
    };
}

static SVGS: &[(&str, &[u8])] = embed![
    "file", "text", "log", "pdf", "zip", "rust", "typescript", "javascript", "react-ts", "react",
    "json", "toml", "yaml", "markdown", "html", "css", "sass", "python", "go", "c", "cpp", "h",
    "csharp", "java", "kotlin", "swift", "php", "ruby", "console", "database", "table", "svelte",
    "astro", "graphql", "vue", "lock", "git", "docker", "image", "svg", "font", "audio", "video",
    "readme", "license", "tune", "settings", "npm", "cargo", "xml", "code", "makefile", "key",
    "folder", "folder-open",
    "folder-src", "folder-src-open",
    "folder-docs", "folder-docs-open",
    "folder-test", "folder-test-open",
    "folder-scripts", "folder-scripts-open",
    "folder-images", "folder-images-open",
    "folder-config", "folder-config-open",
    "folder-git", "folder-git-open",
    "folder-github", "folder-github-open",
    "folder-node", "folder-node-open",
    "folder-dist", "folder-dist-open",
    "folder-components", "folder-components-open",
    "folder-lib", "folder-lib-open",
    "folder-public", "folder-public-open",
    "folder-i18n", "folder-i18n-open",
    "folder-styles", "folder-styles-open",
    "folder-api", "folder-api-open",
    "folder-utils", "folder-utils-open",
    "folder-database", "folder-database-open",
    "folder-claude", "folder-claude-open",
    "folder-vscode", "folder-vscode-open",
    "folder-secure", "folder-secure-open",
    "folder-app", "folder-app-open",
    "folder-plugin", "folder-plugin-open",
    "folder-theme", "folder-theme-open",
];

/// Una sola `Image` por icono: GPUI la rasteriza una vez y la reutiliza.
static IMAGES: LazyLock<HashMap<&'static str, Arc<Image>>> = LazyLock::new(|| {
    SVGS.iter()
        .map(|(name, bytes)| (*name, Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))))
        .collect()
});

/// Icono de un archivo según su nombre: primero nombres exactos, luego la extensión.
pub(crate) fn file_icon(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let by_name = match lower.as_str() {
        "cargo.toml" | "cargo.lock" => Some("cargo"),
        "package.json" | ".npmrc" | ".nvmrc" => Some("npm"),
        "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" | "bun.lockb" | "bun.lock" => Some("lock"),
        "dockerfile" | ".dockerignore" | "docker-compose.yml" | "docker-compose.yaml"
        | "compose.yml" | "compose.yaml" => Some("docker"),
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitkeep" => Some("git"),
        "makefile" | "gnumakefile" | "justfile" => Some("makefile"),
        "tsconfig.json" | "jsconfig.json" => Some("settings"),
        ".editorconfig" | ".prettierrc" | ".eslintrc" | "rust-toolchain" | "rust-toolchain.toml"
        | "rustfmt.toml" | ".rustfmt.toml" | "clippy.toml" => Some("settings"),
        _ => None,
    };
    if let Some(icon) = by_name {
        return icon;
    }
    let stem = lower.split('.').next().unwrap_or_default();
    match stem {
        "readme" | "changelog" | "contributing" => return "readme",
        "license" | "licence" | "copying" => return "license",
        "dockerfile" => return "docker",
        _ => {}
    }
    if lower.starts_with(".env") {
        return "tune";
    }

    let Some((_, ext)) = lower.rsplit_once('.') else {
        return "file";
    };
    match ext {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "js" | "mjs" | "cjs" => "javascript",
        "tsx" => "react-ts",
        "jsx" => "react",
        "json" | "jsonc" | "json5" => "json",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "md" | "mdx" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" | "less" => "sass",
        "py" | "pyi" | "pyw" => "python",
        "go" | "mod" | "sum" => "go",
        "c" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "h" => "h",
        "cs" | "csx" => "csharp",
        "java" | "jar" | "class" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "php" => "php",
        "rb" | "gemspec" | "erb" => "ruby",
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" => "console",
        "sql" | "db" | "sqlite" | "sqlite3" | "prisma" => "database",
        "csv" | "tsv" | "xlsx" | "xls" => "table",
        "svelte" => "svelte",
        "astro" => "astro",
        "graphql" | "gql" => "graphql",
        "vue" => "vue",
        "lock" => "lock",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tiff" | "avif" | "icns" => "image",
        "svg" => "svg",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" => "audio",
        "mp4" | "mov" | "webm" | "mkv" | "avi" => "video",
        "pdf" => "pdf",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" => "zip",
        "txt" | "rtf" => "text",
        "log" => "log",
        "xml" | "plist" | "xsd" | "xsl" => "xml",
        "scm" | "wasm" | "wat" => "code",
        "ini" | "cfg" | "conf" | "config" | "properties" => "settings",
        "env" => "tune",
        "pem" | "key" | "crt" | "cer" | "pub" | "p12" => "key",
        _ => "file",
    }
}

/// Icono de una carpeta según su nombre, cerrada o abierta.
pub(crate) fn folder_icon(name: &str, open: bool) -> &'static str {
    let kind = match name.to_lowercase().as_str() {
        "src" | "source" | "sources" | "code" => "src",
        "doc" | "docs" | "documentation" | "wiki" => "docs",
        "test" | "tests" | "__tests__" | "spec" | "specs" | "e2e" | "testing" => "test",
        "scripts" | "script" | "bin" | "terminal" | "shell" => "scripts",
        "assets" | "images" | "img" | "icons" | "media" | "pictures" | "resources" => "images",
        "config" | "configs" | ".config" | "settings" | "conf" => "config",
        ".git" => "git",
        ".github" | ".gitlab" => "github",
        "node_modules" => "node",
        "target" | "dist" | "build" | "out" | "release" | "debug" => "dist",
        "components" | "component" | "widgets" | "ui" => "components",
        "lib" | "libs" | "vendor" | "packages" | "crates" => "lib",
        "public" | "static" | "www" | "web" => "public",
        "i18n" | "locales" | "locale" | "lang" | "translations" => "i18n",
        "styles" | "style" | "css" | "scss" | "sass" => "styles",
        "api" | "lsp" | "server" | "services" | "routes" => "api",
        "utils" | "util" | "helpers" | "tools" | "shared" | "common" => "utils",
        "db" | "database" | "migrations" | "prisma" | "sql" => "database",
        ".claude" | "claude" | "ai" => "claude",
        ".vscode" | ".idea" | ".zed" => "vscode",
        "auth" | "security" | "secrets" | "keys" | ".ssh" => "secure",
        "app" | "apps" | "pages" | "views" => "app",
        "plugins" | "plugin" | "extensions" | "hooks" => "plugin",
        "theme" | "themes" | "syntax" | "palette" => "theme",
        _ => return if open { "folder-open" } else { "folder" },
    };
    // Las cadenas tienen que ser 'static: se buscan en la tabla ya construida.
    let full = format!("folder-{kind}{}", if open { "-open" } else { "" });
    SVGS.iter().find(|(name, _)| *name == full).map_or("folder", |(name, _)| name)
}

/// Elemento de 16px con el icono `name`.
pub(crate) fn icon(name: &str) -> impl IntoElement {
    let image = IMAGES.get(name).or_else(|| IMAGES.get("file")).cloned().expect("icono file embebido");
    img(image).flex_none().size(px(16.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exists(name: &str) -> bool {
        SVGS.iter().any(|(n, _)| *n == name)
    }

    #[test]
    fn picks_file_icons_by_name_and_extension() {
        assert_eq!(file_icon("main.rs"), "rust");
        assert_eq!(file_icon("Cargo.toml"), "cargo");
        assert_eq!(file_icon("config.toml"), "toml");
        assert_eq!(file_icon("App.tsx"), "react-ts");
        assert_eq!(file_icon("README.md"), "readme");
        assert_eq!(file_icon("LICENSE"), "license");
        assert_eq!(file_icon(".env.local"), "tune");
        assert_eq!(file_icon(".gitignore"), "git");
        assert_eq!(file_icon("Makefile"), "makefile");
        assert_eq!(file_icon("photo.PNG"), "image");
        assert_eq!(file_icon("sin-extension"), "file");
        assert_eq!(file_icon("raro.xyz"), "file");
    }

    #[test]
    fn picks_folder_icons_open_and_closed() {
        assert_eq!(folder_icon("src", false), "folder-src");
        assert_eq!(folder_icon("SRC", true), "folder-src-open");
        assert_eq!(folder_icon(".git", false), "folder-git");
        assert_eq!(folder_icon("cualquiera", false), "folder");
        assert_eq!(folder_icon("cualquiera", true), "folder-open");
    }

    #[test]
    fn every_mapped_icon_is_embedded() {
        let samples = [
            "a.rs", "a.ts", "a.js", "a.tsx", "a.jsx", "a.json", "a.toml", "a.yaml", "a.md", "a.html",
            "a.css", "a.scss", "a.py", "a.go", "a.c", "a.cpp", "a.h", "a.cs", "a.java", "a.kt",
            "a.swift", "a.php", "a.rb", "a.sh", "a.sql", "a.csv", "a.svelte", "a.astro", "a.gql",
            "a.vue", "a.lock", "a.png", "a.svg", "a.ttf", "a.mp3", "a.mp4", "a.pdf", "a.zip",
            "a.txt", "a.log", "a.xml", "a.scm", "a.ini", "a.pem", "Dockerfile", "package.json",
            "yarn.lock", "README.md", "LICENSE", ".env", "Makefile", "tsconfig.json", "x",
        ];
        for sample in samples {
            assert!(exists(file_icon(sample)), "{sample} -> {}", file_icon(sample));
        }
        let folders = [
            "src", "docs", "tests", "scripts", "assets", "config", ".git", ".github",
            "node_modules", "target", "components", "lib", "public", "i18n", "styles", "api",
            "utils", "db", ".claude", ".vscode", "auth", "app", "plugins", "themes", "otra",
        ];
        for folder in folders {
            for open in [false, true] {
                let icon = folder_icon(folder, open);
                assert!(exists(icon), "{folder} -> {icon}");
                assert_eq!(icon.ends_with("-open"), open, "{folder} -> {icon}");
            }
        }
    }
}
