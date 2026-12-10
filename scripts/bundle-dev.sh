#!/usr/bin/env bash
# Wraps the debug binary in a minimal .app so macOS treats it as a normal app
# (bundle ID, Dock icon, menu bar name). Usage: scripts/bundle-dev.sh [--release]
set -euo pipefail
cd "$(dirname "$0")/.."
profile=debug
if [[ "${1:-}" == "--release" ]]; then profile=release; cargo build -p springtail-ui --release; else cargo build -p springtail-ui; fi
app="target/$profile/Springtail.app"
mkdir -p "$app/Contents/MacOS"
cp "target/$profile/springtail-ui" "$app/Contents/MacOS/Springtail"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.springtail.Springtail</string>
  <key>CFBundleName</key><string>Springtail</string>
  <key>CFBundleExecutable</key><string>Springtail</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>15.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
echo "$app"
