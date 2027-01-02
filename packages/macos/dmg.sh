#!/bin/bash
# Makes NAME-macos-arm64.dmg or NAME-macos-x86_64.dmg with the app, from a built program: packages/macos/dmg.sh PROGRAM
set -euo pipefail
name=http-remote-pc-control
title="HTTP Remote PC Control"
id=com.github.akoidan.$name
program=$(realpath "$1")
arch=$(lipo -archs "$program")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
contents="$work/$title.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
install -m 755 "$program" "$contents/MacOS/$name"
cp "assets/$name.icns" "$contents/Resources/"
cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundleIconFile</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleName</key><string>$title</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint -s "$contents/Info.plist"
# without a certificate. Apple Silicon doesn't start files without any signature
codesign --force --sign - --identifier "$id" "$work/$title.app"
codesign --verify --strict --deep "$work/$title.app"
ln -s /Applications "$work/Applications"
hdiutil create -quiet -ov -format UDZO -fs HFS+ -volname "$title" -srcfolder "$work" "$name-macos-$arch.dmg"
