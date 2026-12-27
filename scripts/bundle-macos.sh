#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 ]]; then
    echo "Usage: $0 GPUI_BINARY OUTPUT_DIRECTORY" >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
binary=$1
output=$2
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/crates/rssterm-gpui/Cargo.toml")
app="$output/rssterm.app"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$binary" "$app/Contents/MacOS/rssterm"
install -m 644 "$root/crates/rssterm-gpui/assets/rssterm.icns" "$app/Contents/Resources/rssterm.icns"
install -m 644 "$root/vendor/mkit-core/LICENSE" "$app/Contents/Resources/mkit-LICENSE"
install -m 644 "$root/vendor/mkit-core/NOTICE" "$app/Contents/Resources/mkit-NOTICE"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>rssterm</string>
    <key>CFBundleIdentifier</key><string>com.sanjee.rssterm</string>
    <key>CFBundleName</key><string>rssterm</string>
    <key>CFBundleIconFile</key><string>rssterm</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.news</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

plutil -lint "$app/Contents/Info.plist"
