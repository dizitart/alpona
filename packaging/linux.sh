#!/bin/sh
# Builds target/dist/alpona-*.{tar.gz,deb,rpm} for this machine's processor.
# The .deb needs dpkg-deb and the .rpm needs rpmbuild; what is missing is skipped.
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked -p alpona
bin=${CARGO_TARGET_DIR:-target}/release/alpona
out=${CARGO_TARGET_DIR:-target}/linux
dist=${CARGO_TARGET_DIR:-target}/dist
mkdir -p "$dist"
version=$("$bin" --version | cut -d' ' -f2)
arch=$(uname -m)
root=$out/root
mkdir -p "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/doc/alpona" \
    "$root/usr/share/icons/hicolor/256x256/apps" "$root/usr/share/icons/hicolor/scalable/apps"
install -m755 "$bin" "$root/usr/bin/alpona"
install -m644 packaging/alpona.desktop "$root/usr/share/applications/alpona.desktop"
install -m644 packaging/icon.png "$root/usr/share/icons/hicolor/256x256/apps/alpona.png"
install -m644 packaging/icon.svg "$root/usr/share/icons/hicolor/scalable/apps/alpona.svg"
install -m644 LICENSE "$root/usr/share/doc/alpona/copyright"
tar -C "$root" --owner=0 --group=0 -czf "$dist/alpona-$version-linux-$arch.tar.gz" usr

if command -v dpkg-deb >/dev/null; then
    mkdir -p "$out/deb/DEBIAN"
    cp -a "$root/usr" "$out/deb/"
    glibc=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | cut -d_ -f2 | sort -uV | tail -1)
    cat > "$out/deb/DEBIAN/control" <<END
Package: alpona
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Alpona developers <noreply@users.noreply.github.com>
Section: utils
Priority: optional
Installed-Size: $(du -sk "$root" | cut -f1)
Depends: curl, libc6 (>= $glibc), libgcc-s1, libfontconfig1, libfreetype6, libxkbcommon0, libxkbcommon-x11-0, libxcb1, libwayland-client0, libvulkan1, mesa-vulkan-drivers | vulkan-icd
Recommends: pkexec | policykit-1, xdg-desktop-portal
Description: Disk map and cleaner
 Shows where disk space went and cleans it after a dry run.
END
    dpkg-deb --root-owner-group --build "$out/deb" "$dist/alpona_${version}_$(dpkg --print-architecture).deb"
fi

if command -v rpmbuild >/dev/null; then
    cat > "$out/alpona.spec" <<END
Name: alpona
Version: $version
Release: 1
Summary: Disk map and cleaner
License: GPL-3.0-or-later
Requires: curl, fontconfig, libxkbcommon-x11, vulkan-loader, mesa-vulkan-drivers
Recommends: polkit, xdg-desktop-portal
%description
Shows where disk space went and cleans it after a dry run.
%install
cp -a $(realpath "$root")/usr %{buildroot}/
%files
/usr/bin/alpona
/usr/share/applications/alpona.desktop
/usr/share/icons/hicolor/*/apps/alpona.*
/usr/share/doc/alpona
END
    rpmbuild --quiet -bb --define "_topdir $(realpath "$out")/rpm" --define "_rpmdir $(realpath "$dist")" \
        --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" "$out/alpona.spec"
fi
ls -lh "$dist"
