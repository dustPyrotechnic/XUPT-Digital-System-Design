#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

FPGA_CONSOLE_WORKSPACE="$(cd ../.. && pwd -P)"
export FPGA_CONSOLE_WORKSPACE
cargo build --release --locked --target-dir target
pkg=$(cargo pkgid --locked)
version=${pkg##*[@#]}
app='build/FPGA Console.app'
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 target/release/fpga-console "$app/Contents/MacOS/fpga-console"
install -m 644 macos/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>FPGA Console</string>
    <key>CFBundleDisplayName</key><string>FPGA Console</string>
    <key>CFBundleIdentifier</key><string>com.dustpyrotechnic.fpga-console</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleExecutable</key><string>fpga-console</string>
    <key>CFBundleIconFile</key><string>AppIcon.icns</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSDownloadsFolderUsageDescription</key><string>读取课程实验源码、约束和构建报告，并在实验目录中运行构建任务。</string>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
printf '%s\n' "$PWD/$app"
