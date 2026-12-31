<div align="center">

![Alpona. See what fills your disk. Sweep out what you choose. Free software for macOS, Linux and Windows.](site/static/img/banner.webp)

# Alpona

A disk map and cleaner for macOS, Linux and Windows. Native, small, free software.

[Website](https://alpona.dizitart.com) &nbsp; [Manual](https://alpona.dizitart.com/manual/) &nbsp; [Guides](https://alpona.dizitart.com/guides/) &nbsp; [Compare](https://alpona.dizitart.com/compare/) &nbsp; [Download](https://github.com/dizitart/alpona/releases) &nbsp; [Discord](https://discord.dizitart.com) &nbsp; [Report a problem](https://github.com/dizitart/alpona/issues)

[![Build](https://github.com/dizitart/alpona/actions/workflows/build.yml/badge.svg)](https://github.com/dizitart/alpona/actions/workflows/build.yml) [![Licence: GPL v3 or later](https://img.shields.io/badge/licence-GPL--3.0--or--later-5a2fc4)](LICENSE) [![Discord](https://img.shields.io/discord/1565965879177519118?logo=discord&logoColor=white&label=Discord&color=5865F2)](https://discord.dizitart.com)
</div>

![The disk map: coloured rings of folders beside a list with sizes](site/static/img/map.webp)

> [!IMPORTANT]
> Alpona is an early release. **Dry run is on when you first open it, and nothing can be removed while it is on.** Keep a backup, and look at what it proposes on your computer before you switch it off. [What has been tested](#what-has-been-tested) says how far to trust it.

## What it does

| | |
|---|---|
| **Disk map** | A whole disk or one folder as rings, with search and a list. Shows the space that no folder accounts for, too. |
| **Smart Scan** | Caches, logs, old installers, build files, device backups. Each find is marked Safe, Review or Careful, and only Safe ones are ticked. |
| **Large and old files** | The biggest files in your home folder, by when you last used them. |
| **Duplicates** | Files with exactly the same content. One copy always stays. |
| **Apps** | Uninstalls an app the way your system does it, then lists what it left. Also finds what earlier apps left behind. |
| **Startup items** | Programs that start by themselves, each with a switch. |
| **Maintenance** | Your system's own repair tools, and on a Mac purgeable and hidden space. |
| **History** | What was removed, with a way back while it is still in the Trash. |

<p>
<img src="site/static/img/feature-map.webp" width="49%" alt="Your whole disk in one picture: the disk map">
<img src="site/static/img/feature-review.webp" width="49%" alt="Nothing goes before you have seen it: the review with every path, reason and size">
<img src="site/static/img/feature-smart-scan.webp" width="49%" alt="Finds what is safe to clear: Smart Scan results marked by risk">
<img src="site/static/img/feature-apps.webp" width="49%" alt="Uninstall, then clear what stayed: the Apps page">
</p>

## How it protects your files

- You see every path before anything happens, and the same checks run in a dry run and for real.
- Items go to the Trash unless you choose otherwise for that one cleanup.
- Just before removal, each item is compared with what you saw. Anything that changed is skipped.
- System folders, home folders, your main folders themselves, keys and password stores are refused, whatever is ticked.
- One module, [`core::clean`](crates/core/src/clean.rs), is the only code that may remove or move files.
- It collects nothing. It goes online only to ask GitHub for a newer version, and you can switch that off.

## Install

Take the file for your system from [Releases](https://github.com/dizitart/alpona/releases). All of them come for Intel or AMD and for Arm.

| System | File |
|---|---|
| macOS 13 or later | `brew install --cask dizitart/tap/alpona`, or the `.dmg` (one file for both kinds of Mac) |
| Windows | `-setup.exe`, or `.zip` without installation |
| Ubuntu, Debian | `sudo apt install ./alpona_….deb` |
| Fedora | `sudo dnf install ./alpona-….rpm` |
| Other Linux | `.tar.gz` |

The files are not signed with an Apple or Microsoft certificate yet, so both systems show a warning the first time. The [manual](https://alpona.dizitart.com/manual/#install) shows what to do. On a Mac, add Alpona with + under System Settings, Privacy & Security, Full Disk Access to see every folder.

## Updates

When there is a newer version, Alpona says so and installs it if you press **Update**. The file is checked against the checksum GitHub lists before it is used. `alpona update` does the same in a terminal, and `brew upgrade` works for a copy from Homebrew. The switch is under Maintenance.

## In a terminal

```sh
alpona scan ~/Movies                    # sizes of a folder; --json for scripts
alpona junk                             # what the cleanup rules find
alpona leftovers                        # files of apps that are gone
alpona clean ~/old --save plan.json     # dry run: writes a plan, changes nothing
alpona clean --execute plan.json        # carries out that plan
alpona update --install                 # gets the newest version
```

## How it finds what an app left behind

1. **Identity:** folders that carry the app's own ID, such as its bundle ID on a Mac.
2. **Known files:** [`rules/known`](rules/known) lists where several thousand apps keep their files. [`tools/known.py`](tools/known.py) builds it from Homebrew, Winapp2, BleachBit, Mackup and xdg-ninja, and leaves out shared folders, system files, keys and wallets. A workflow proposes a refresh every month.
3. **Name:** folders named like the app. These are marked "check first".

Leftovers of apps that are already gone are always a guess, so none of them is ticked for you.

## What has been tested

| System | State |
|---|---|
| macOS on Apple silicon | All automatic tests, whole-disk scans, dry runs on a real Mac |
| macOS on Intel | Built, not run on a real Intel Mac |
| Ubuntu 26.04 on Arm | All automatic tests; used on the desktop: whole-disk scan, removing leftovers, putting them back |
| Debian 13, Fedora | Packages install and the window opens (in containers) |
| Windows 11 on Arm | All automatic tests; used on the desktop: installer, whole-disk scan, Smart Scan, uninstalling an app, removing its leftovers, putting one back |
| Windows on Intel or AMD | All automatic tests; used on a desktop: installer, updating, disk map, Smart Scan, dry run, duplicates |

Not yet tried on a real computer: removing items that need an administrator, switching startup items, most maintenance tasks, and screen readers. [PLAN.md](PLAN.md) has the details.

## Build it yourself

You need [Rust](https://rustup.rs) 1.100 or later.

| System | Also needed | Command | Result |
|---|---|---|---|
| macOS | Xcode with the Metal toolchain | `packaging/mac.sh` | `target/Alpona.app` |
| Linux | clang, cmake, pkg-config and the libraries in [build.yml](.github/workflows/build.yml) | `packaging/linux.sh` | `target/dist` |
| Windows | Visual Studio C++ tools, Windows SDK; Inno Setup 6 for the installer | `packaging\windows.ps1` | `target\dist` |

To put a version in the Microsoft Store, follow [its guide](packaging/store/GUIDE.md). [`art.py`](packaging/store/art.py) draws all pictures.

While working on it: `cargo run -p alpona`, `cargo test --workspace`. The website is in [`site`](site): `python3 site/build.py`.

## Take part

[CONTRIBUTING.md](CONTRIBUTING.md) explains the code and the rules for changes that touch deletion. Report security problems [privately](SECURITY.md). To ask or talk first, join the [Dizitart Discord](https://discord.dizitart.com).

## Also by Dizitart

[Kruftle](https://github.com/dizitart/kruftle) is for developers: it finds your projects and frees their build files with each toolchain's own clean command.

## Name and licence

An alpona is a Bengali pattern of white rice paste, painted ring by ring on a floor that has just been swept.

Alpona is free software under the [GNU General Public License, version 3 or later](LICENSE). The known-files table comes from other open projects; [its README](rules/known/README.md) names them and their licences.
