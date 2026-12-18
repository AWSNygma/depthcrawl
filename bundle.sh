#!/bin/zsh
# Builds "Depthcrawl.app" (release) next to this script.
set -euo pipefail
cd "${0:A:h}"
cargo build --release
APP="Depthcrawl.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/depthcrawl "$APP/Contents/MacOS/"
cp macos/Info.plist "$APP/Contents/"
codesign --force --sign - --identifier com.markbaldwin.depthcrawl "$APP" >/dev/null
echo "Built $PWD/$APP"
