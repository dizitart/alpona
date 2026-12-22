# Alpona

See where your disk space went, preview exactly what a cleanup would remove, then clean it. A fast native app in Rust for macOS, with Windows and Linux to follow.

**Status: early macOS version (0.1.0).** It has had automated tests and dry runs on one Mac, not daily use. Windows and Linux are not ready. See [PLAN.md](PLAN.md) for what is and is not verified.

## What it does
- Ring map of a disk or folder, with search and a collector
- Smart Scan for caches, logs, old installers and developer files
- Large and old files, exact duplicates, app uninstaller, startup items, maintenance
- **Dry run is on by default.** While it is on, cleanups, startup switches and maintenance tasks change nothing. Real cleanups use the Trash unless you choose otherwise.

## Build on macOS
Needs Rust 1.100 or later and Xcode's command line tools.

```sh
packaging/mac.sh
```

This makes `target/Alpona.app`; drag it to Applications. To see every folder, turn on Alpona in System Settings > Privacy & Security > Full Disk Access.

The same program works in a terminal: `alpona --help`.

Alpona is the Bengali art of painting ringed patterns on a freshly cleaned floor.

## Licence
GPL-3.0-or-later. See [LICENSE](LICENSE).
