#!/bin/sh
# Builds target/Alpona.app. Signs with $SIGN_ID, or ad hoc (this Mac only) when it is not set.
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release -p alpona
app=target/Alpona.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
version=$(target/release/alpona --version | cut -d' ' -f2)
sed "s/VERSION/$version/" packaging/Info.plist > "$app/Contents/Info.plist"
cp target/release/alpona "$app/Contents/MacOS/alpona"
cp packaging/icon.icns LICENSE "$app/Contents/Resources/"
codesign --force --options runtime --sign "${SIGN_ID:--}" "$app"
codesign --verify --strict "$app"
du -sh "$app"
