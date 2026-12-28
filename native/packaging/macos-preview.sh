#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

target=aarch64-apple-darwin
binary="native/target/$target/release/pulse-native"
version=$(awk -F '"' '/^version = "/ {print $2; exit}' native/Cargo.toml)
output=preview
staging="$output/staging"
app="$staging/Pulse Native.app"
executable="$app/Contents/MacOS/Pulse Native"
dmg="$output/Pulse-Native-macOS-arm64.dmg"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$binary" "$executable"
install -m 644 src-tauri/icons/icon.icns "$app/Contents/Resources/Pulse.icns"
install -m 644 native/ui/fonts/OFL-Inter.txt "$app/Contents/Resources/OFL-Inter.txt"
ln -s /Applications "$staging/Applications"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Pulse Native</string>
    <key>CFBundleDisplayName</key><string>Pulse Native</string>
    <key>CFBundleExecutable</key><string>Pulse Native</string>
    <key>CFBundleIdentifier</key><string>cl.pulse.native.preview</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>Pulse.icns</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

plutil -lint "$app/Contents/Info.plist"
test "$(lipo -archs "$executable")" = arm64
otool -L "$executable" | tee "$output/linkage.txt"
cargo tree --manifest-path native/Cargo.toml --locked --target "$target" -e normal --prefix none     > "$output/dependencies.txt"
if grep -Ei '(tauri|webkit|javascriptcore|webview|quick-js|boa_engine|deno_core)'     "$output/linkage.txt" "$output/dependencies.txt"; then
    echo 'Unexpected browser or JavaScript runtime in the native build.'
    exit 1
fi

codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --verbose=2 "$app"
hdiutil create -srcfolder "$staging" -volname "Pulse Native Preview" -format UDZO "$dmg"
hdiutil verify "$dmg"
