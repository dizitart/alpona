# Alpona

See where your disk space went, preview exactly what a cleanup would remove, then clean it. A fast native app in Rust for macOS, Linux and Windows.

**Status: early version (0.1.0).** On macOS it has had automated tests and dry runs on one Mac, not daily use. The Linux version was tested in containers, not on a real desktop. The Windows version has never run on real Windows; do not use it on files you need. See [PLAN.md](PLAN.md) for what is and is not verified.

## What it does
- Ring map of a disk or folder, with search and a collector
- Smart Scan for caches, logs, old installers and developer files
- Large and old files, exact duplicates, startup items, maintenance
- App uninstaller that then lists what the app left behind, and what earlier apps left
- **Dry run is on by default.** While it is on, cleanups, startup switches and maintenance tasks change nothing. Real cleanups use the Trash unless you choose otherwise.

## Build on macOS
Needs Rust 1.100 or later and Xcode's command line tools.

```sh
packaging/mac.sh
```

This makes `target/Alpona.app`; drag it to Applications. To see every folder, turn on Alpona in System Settings > Privacy & Security > Full Disk Access.

## Build on Linux
Needs Rust 1.100 or later, clang, cmake, pkg-config and the development packages of xkbcommon-x11, wayland, fontconfig, freetype and xcb ([ci.yml](.github/workflows/ci.yml) has the Ubuntu names).

```sh
packaging/linux.sh
```

This makes a `.tar.gz`, and a `.deb` and `.rpm` where their tools exist, in `target/linux`. The app needs a working Vulkan driver.

## Build on Windows
Needs Rust 1.100 or later and Visual Studio's C++ tools with the Windows SDK. `packaging\windows.ps1` makes a `.zip` in `target\windows`.

## Terminal
The same program works in a terminal: `alpona --help`.

Alpona is the Bengali art of painting ringed patterns on a freshly cleaned floor.

## Licence
GPL-3.0-or-later. See [LICENSE](LICENSE).
