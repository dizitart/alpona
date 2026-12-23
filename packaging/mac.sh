#!/bin/sh
# Builds target/Alpona.app for this Mac. `mac.sh universal` builds for Intel and Apple silicon and also makes
# target/dist/alpona-<version>-macos.{dmg,zip}. Signs with $SIGN_ID, or ad hoc when it is not set.
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
app=target/Alpona.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ "${1:-}" = universal ]; then
    cargo build --release --locked -p alpona --target aarch64-apple-darwin --target x86_64-apple-darwin
    lipo -create -output "$app/Contents/MacOS/alpona" target/*-apple-darwin/release/alpona
    lipo "$app/Contents/MacOS/alpona" -verify_arch arm64 x86_64
else
    cargo build --release --locked -p alpona
    cp target/release/alpona "$app/Contents/MacOS/alpona"
fi
version=$("$app/Contents/MacOS/alpona" --version | cut -d' ' -f2)
sed "s/VERSION/$version/" packaging/Info.plist > "$app/Contents/Info.plist"
cp packaging/icon.icns LICENSE "$app/Contents/Resources/"
codesign --force --options runtime --sign "${SIGN_ID:--}" "$app"
codesign --verify --strict "$app"
du -sh "$app"

if [ "${1:-}" = universal ]; then
    name=target/dist/alpona-$version-macos
    mkdir -p target/dist target/dmg
    ditto -c -k --keepParent "$app" "$name.zip"
    ditto "$app" target/dmg/Alpona.app
    ln -sfh /Applications target/dmg/Applications
    hdiutil create -quiet -volname Alpona -srcfolder target/dmg -ov -format UDZO "$name.dmg"
    ls -lh target/dist
fi
