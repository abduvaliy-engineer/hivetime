#!/usr/bin/env bash
# Builds hivetime-X.Y.Z.dmg for Intel and Apple Silicon Macs (Q182). Run on macOS; writes to installer/output.
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
out=installer/output
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/image/hivetime.app"
export MACOSX_DEPLOYMENT_TARGET=11.0

for arch in x86_64 aarch64; do
    cargo build --release --locked --target "$arch-apple-darwin"
done
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"
lipo -create -output "$app/Contents/MacOS/hivetime" \
    target/x86_64-apple-darwin/release/hivetime target/aarch64-apple-darwin/release/hivetime

icons="$work/hivetime.iconset"
mkdir "$icons"
for size in 16 32 128 256; do
    sips -z "$size" "$size" assets/logo-256.png --out "$icons/icon_${size}x${size}.png" >/dev/null
done
sips -z 32 32 assets/logo-256.png --out "$icons/icon_16x16@2x.png" >/dev/null
sips -z 64 64 assets/logo-256.png --out "$icons/icon_32x32@2x.png" >/dev/null
sips -z 256 256 assets/logo-256.png --out "$icons/icon_128x128@2x.png" >/dev/null
iconutil -c icns "$icons" -o "$app/Contents/Resources/hivetime.icns"

# Tells the app it did not come from hivetime.sh, so its update notice points to the next disk image.
touch "$app/Contents/Resources/from-dmg"
cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>hivetime</string>
    <key>CFBundleDisplayName</key><string>hivetime</string>
    <key>CFBundleIdentifier</key><string>com.github.abduvaliy-engineer.hivetime</string>
    <key>CFBundleExecutable</key><string>hivetime</string>
    <key>CFBundleIconFile</key><string>hivetime</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSAppNapIsDisabled</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
# Ad hoc: Apple Silicon runs nothing unsigned. A Developer ID and notarization would end the first-open warning.
codesign --force --sign - "$app"
codesign --verify --strict "$app"

ln -s /Applications "$work/image/Applications"
hdiutil create -quiet -volname hivetime -srcfolder "$work/image" -format UDZO -ov "$out/hivetime-$version.dmg"
(cd "$out" && shasum -a 256 "hivetime-$version.dmg" >"hivetime-$version.dmg.sha256")
echo "$out/hivetime-$version.dmg"
