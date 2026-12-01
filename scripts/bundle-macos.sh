#!/bin/sh
# Compila S-IDE en release y lo instala como /Applications/S-IDE.app.
# Uso: scripts/bundle-macos.sh [carpeta-destino]   (por defecto /Applications)
set -eu

cd "$(dirname "$0")/.."
dest="${1:-/Applications}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"

cargo build --release --bin side

app="target/release/S-IDE.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/side "$app/Contents/MacOS/side"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>S-IDE</string>
    <key>CFBundleDisplayName</key><string>S-IDE</string>
    <key>CFBundleIdentifier</key><string>dev.s-ide.app</string>
    <key>CFBundleExecutable</key><string>side</string>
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
echo "Instalado en $dest/S-IDE.app"
