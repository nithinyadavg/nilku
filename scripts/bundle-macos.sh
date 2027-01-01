#!/bin/bash
# Builds dist/Nilku.app. Add --universal to support both Apple silicon and Intel.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=13.0
app=dist/Nilku.app
mkdir -p dist
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

if [ "${1:-}" = "--universal" ]; then
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add "$t"
    cargo build --release --locked --target "$t"
  done
  lipo -create -output "$app/Contents/MacOS/nilku" target/{aarch64,x86_64}-apple-darwin/release/nilku
else
  cargo build --release --locked
  cp target/release/nilku "$app/Contents/MacOS/nilku"
fi

icons=$(mktemp -d)/Nilku.iconset
mkdir "$icons"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$icons/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/Nilku.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Nilku</string>
  <key>CFBundleIdentifier</key><string>me.nithinyadavg.nilku</string>
  <key>CFBundleExecutable</key><string>nilku</string>
  <key>CFBundleIconFile</key><string>Nilku</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSCameraUsageDescription</key><string>A website you opened wants to use the camera.</string>
  <key>NSMicrophoneUsageDescription</key><string>A website you opened wants to use the microphone.</string>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Built $app"
