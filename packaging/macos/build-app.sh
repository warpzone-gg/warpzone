#!/bin/bash
# Wrap the universal launcher binary into Warpzone.app, on macOS or on Linux
# (cross build from Linux, or the release workflow on a Mac).
#   packaging/macos/build-app.sh <warpzone binary> <version> <output dir> [<icon png>]
# The icon comes from `<binary> --render-icon` unless given (on Linux the Mac
# binary cannot run). Ad-hoc signed (codesign on macOS, rcodesign on Linux
# when installed), not notarised: the first start needs right-click > Open.
set -euo pipefail
bin=$1 ver=$2 out=$3 icon=${4:-}
here=$(cd "$(dirname "$0")" && pwd)
app="$out/Warpzone.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/warpzone"
chmod 755 "$app/Contents/MacOS/warpzone"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if [ -z "$icon" ]; then
  "$bin" --render-icon "$tmp/icon.png"
  icon=$tmp/icon.png
fi
if command -v iconutil >/dev/null; then
  mkdir "$tmp/warpzone.iconset"
  for s in 16 32 128 256; do
    sips -z $s $s "$icon" --out "$tmp/warpzone.iconset/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2)); [ $d -le 256 ] && sips -z $d $d "$icon" --out "$tmp/warpzone.iconset/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns -o "$app/Contents/Resources/warpzone.icns" "$tmp/warpzone.iconset"
else
  python3 -I "$here/../../tools/png-to-icns.py" "$icon" "$app/Contents/Resources/warpzone.icns"
fi
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Warpzone</string>
  <key>CFBundleDisplayName</key><string>Warpzone</string>
  <key>CFBundleIdentifier</key><string>gg.warpzone.launcher</string>
  <key>CFBundleVersion</key><string>$ver</string>
  <key>CFBundleShortVersionString</key><string>$ver</string>
  <key>CFBundleExecutable</key><string>warpzone</string>
  <key>CFBundleIconFile</key><string>warpzone</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Warpzone link</string>
      <key>CFBundleURLSchemes</key><array><string>warpzone</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
# The fonts' licences travel with the bundle, wherever the player moves it.
cp "$here/../../assets/fonts/"*-OFL.txt "$app/Contents/Resources/"
# Ad-hoc signature over the whole bundle (Apple Silicon refuses unsigned code).
if command -v codesign >/dev/null; then
  codesign --force --deep --sign - "$app"
elif command -v rcodesign >/dev/null; then
  rcodesign sign "$app" >/dev/null
else
  echo "build-app.sh: no codesign/rcodesign: only the linker's ad-hoc signature of the binary" >&2
fi
