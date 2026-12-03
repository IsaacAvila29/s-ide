#!/bin/sh
# Borra la instalación anterior, compila S-IDE en release y lo instala como /Applications/S-IDE.app.
# Uso: scripts/bundle-macos.sh [carpeta-destino]   (por defecto /Applications)
#
# Cada instalación sube en 1 el número guardado en `.install-version` y lo dibuja en
# números romanos (I, II, III…) sobre el icono de la app y en la insignia del Dock, para
# comprobar a simple vista que se está usando la versión más reciente.
set -eu

cd "$(dirname "$0")/.."
dest="${1:-/Applications}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"

install_version=$(( $(cat .install-version 2>/dev/null || echo 0) + 1 ))
roman="$(python3 -c "import importlib.util as u; s=u.spec_from_file_location('i','scripts/app-icon.py'); m=u.module_from_spec(s); s.loader.exec_module(m); print(m.roman($install_version))")"

SIDE_INSTALL_ROMAN="$roman" cargo build --release --bin side

app="target/release/S-IDE.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/side "$app/Contents/MacOS/side"
python3 scripts/app-icon.py "$install_version" "$app/Contents/Resources/S-IDE.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>S-IDE</string>
    <key>CFBundleDisplayName</key><string>S-IDE</string>
    <key>CFBundleIdentifier</key><string>dev.s-ide.app</string>
    <key>CFBundleExecutable</key><string>side</string>
    <key>CFBundleIconFile</key><string>S-IDE</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <!-- Desde el Dock/Finder no hay terminal que soltar: no relanzar en segundo plano. -->
    <key>LSEnvironment</key>
    <dict><key>SIDE_FOREGROUND</key><string>1</string></dict>
</dict>
</plist>
PLIST

# Firma ad hoc para que macOS lo deje abrir en Apple Silicon.
codesign --force --sign - "$app"

rm -rf "$dest/S-IDE.app"
cp -R "$app" "$dest/S-IDE.app"
echo "$install_version" > .install-version

# Que Finder y el Dock tomen el icono nuevo en vez del que tenían en caché.
touch "$dest/S-IDE.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
    -f "$dest/S-IDE.app" 2>/dev/null || true
echo "Instalado en $dest/S-IDE.app (versión $roman)"
