# Architecture: Alpona

*Alpona is the Bengali art of painting ringed white patterns on a freshly cleaned floor.*

One native Rust app: see where the space went, preview exactly what a cleanup would do, then do it. Works offline; goes online only to look for a new version. Licence: GPL-3.0-or-later.

## Principles
1. **Nothing is deleted that was not first shown.** Dry run and real run share one code path.
2. **Honest numbers.** Show the bytes a delete really frees, not the file's apparent size.
3. **Light.** One small binary, no web engine, no background process unless asked for.
4. **Use the system's own tool** where one exists (`tmutil`, DISM, package managers) instead of deleting its files.

## Layout
```
crates/core   scan, tree, rules, clean, dupes, apps; platform code behind cfg(target_os). No UI.
crates/app    the `alpona` binary: GPUI app and the terminal commands
rules/        cleanup rules and rules/known, both compiled into the program
packaging/    icon and one script per system; packages land in target/dist
site/         website and manual
tools/        known.py, which builds rules/known
```
Platform code is plain functions chosen by `cfg`, not a trait hierarchy: only one is ever compiled in.

## UI toolkit: GPUI 0.3
Checked 2026-12-22, as the owner asked, with egui as the fallback.

| Need | Finding |
|---|---|
| Standalone use | Own repo and crates.io release since 2026-12-09; Apache-2.0, compatible with GPLv3 |
| Platforms | Metal, DirectX 11 and wgpu backends. **Only macOS was run here** |
| Drawing the map | Spike: 3,000 animated ring segments at 74 fps on a 75 Hz display (M2 Pro), about 4 ms per frame to build and paint |
| Weight | Spike: 6.4 MB stripped binary, 47 MB footprint, no measurable CPU when idle |
| Accessibility | AccessKit is built in; not yet tried with a screen reader |

Costs we accept:
- Before 1.0, updates can break the API. Pin exact versions and upgrade on purpose, never in passing.
- It follows the latest stable Rust: 0.3.0 does not build on 1.99.1.
- macOS builds need Xcode's Metal Toolchain, or the `runtime_shaders` feature, which the spike used. Use the feature until startup time says otherwise.
- Windows that are not focused are limited to 30 fps. That is a power saving, not a bug.

The core never imports GPUI, so changing toolkit would cost the UI crate only.

## Scan engine
| System | Fast path | Fallback |
|---|---|---|
| macOS | `getattrlistbulk`: many entries and sizes per call | `readdir` + `lstat` |
| Windows | `GetFileInformationByHandleEx`: many entries per call (reading the Master File Table is not built) | same |
| Linux | `getdents64` + `statx` | same |

- A work-stealing pool over folders. The UI reads a snapshot about 10 times a second and never waits on the scan.
- **Tree:** folders and files of 1 MiB or more are nodes; smaller files are folded into their folder and shown as a count and a total. This keeps memory low on disks with millions of files.
- **Counted once:** hard links by (device, inode). Firmlinks: start from `/` and skip the second route through `/System/Volumes/Data`.
- **Bytes freed:** macOS `ATTR_CMNEXT_PRIVATESIZE` (confirmed in this Mac's manual page: bytes "which would be freed immediately if the file were deleted"). It is per file, so when *all* clones of a file are selected the plan states a minimum, not an exact figure.
- **Cloud placeholders** (iCloud, OneDrive) use no local space and are never opened, because reading one downloads it.
- **Hidden space** = used space minus what the scan found. Shown, never hidden, with the known causes.

## Clean engine
```
selection -> CleanPlan -> dry-run report -> user confirms -> re-check -> Trash or delete -> log
                              '-- dry-run mode ends here
```
A plan item holds: path, device, inode, type, size, modified time, freed bytes, reason (rule id or "chosen by you"), action.

Safety rules, enforced in `core::clean`, which the administrator run uses too:
- **Protection list in code**, not in rules: system folders, home and volume roots, the user's main document folders themselves, keychains, password stores, SSH and GPG keys, Alpona itself.
- **Re-check before acting:** open the parent without following symlinks, compare identity, act relative to that handle. A changed item is skipped and reported.
- **Folders** are measured again at execution (size, file count, newest change). If anything differs, the whole folder is skipped.
- **Trash by default.** Trashing frees no space until the Trash is emptied, and the UI says so. Rebuildable caches may be removed permanently if the user picks that for the run.
- Cross-volume moves to the Trash are refused instead of silently turning into copies.
- Rules come only with the app. None are downloaded.

## Access to every folder
"Every folder" means everything the system permits:
- **macOS:** Full Disk Access is granted by the user in System Settings; an app cannot grant it to itself. Root-owned folders also need an administrator password. The sealed system volume and SIP-protected files can be measured but not changed, even by root.
- **Windows:** elevation through UAC. **Linux:** polkit.

The app always runs as the normal user. For root-owned items it asks macOS for an administrator password (`osascript`) and runs itself once as `alpona __admin clean|measure <request> <hash>`. The hash is part of the approved command, so a request file changed afterwards is refused. Protection and identity are checked again. Root writes no history; the app does.

This replaced the planned `SMAppService` helper: no background process, and it works without a Developer ID. Known limits: a password for each run, and the program being run as root lives in `/Applications`, which administrators' own processes can change. Revisit once the app has a Developer ID. **Not yet run as root.**

## Look and feel
Redrawn on 2026-12-23: the owner found the first, neutral look bland and asked for something as rich as CleanMyMac.
- **Idea:** every page is its own scene (`crates/app/src/ui/scene.rs`): a jewel-coloured gradient with two soft lights, and an alpona flower with the page's own petals. White text on glass panels. There is one look; the system's light or dark setting does not change it.
- **Colour:** the map's top folders take festival powders (marigold, vermilion, lotus, violet, sky, peacock, leaf, turmeric); children are lighter tints.
- **Layout:** pages with nothing to show yet have a headline, the flower and one round button. The map page keeps map left, list right, collector below.
- **Type:** Avenir Next for headlines and big numbers, the system font for the rest.
- **Text size:** pages give sizes in `u()`, which follows the text size; it starts from the system's setting (Windows, GNOME), changes with Cmd/Ctrl and + or -, and never grows past what leaves 940x620 units of room.

- **Motion:** petals open and colours glide when a page opens, map rings unfold, big numbers count up, the flower turns faster while work runs. Idle motion is capped at 30 fps and runs only in the front window. Reduced motion turns all of it off.
- **Cost (M2 Pro):** 3 to 4% of one core while a flower is on screen in the front window, none in the background, 45 MB.
- **Words:** say what happens. "Move 214 items to Trash, frees 8.2 GB when emptied", never "Optimise".

## Dependencies
`gpui`, `gpui_platform`, `objc2-foundation` (Trash, macOS only), `blake3`, `rayon`, `serde`, `toml`, `plist`, `serde_json`, `libc`. `image` only in the developer feature `shots`, which draws every page to PNG files. Anything more needs a reason in the commit message. No database: settings and log are plain files.

## Purgeable and hidden space (Mac)
`core::space` reads three things: purgeable bytes, local Time Machine snapshots (`tmutil`) and the system volumes that share the startup disk (`diskutil`).
- macOS has no public call to free purgeable space. Alpona uses `CacheDeleteCopyPurgeableSpaceWithInfo` and `CacheDeletePurgeSpaceWithInfo` from Apple's private `CacheDelete` framework, found at run time. If they disappear, the page says "Not reported" and nothing else breaks. This rules out the Mac App Store, which was out of scope already.
- macOS chooses the files, so this does not go through `core::clean` and there is no list to review. It asks first, and a dry run only says how much it would ask for.
- The purge call was tried on an empty disk image, never on a real disk.

## Uninstalling and leftovers
| System | The app itself | What it left |
|---|---|---|
| macOS | the bundle goes to the Trash like any item | matched by bundle id and group container; by name only is marked "check first" |
| Linux | apt, dnf, zypper, pacman, Flatpak or Snap, through `pkexec` where needed | XDG folders, dot folders, `~/.var/app`, by id or name |
| Windows | its own registered uninstaller | AppData, ProgramData, shortcuts and the install folder, by name only |

- After any uninstall the same panel lists what is still there. Nothing found by name alone is ticked for you, and everything goes through the usual review.
- **Known files.** `rules/known/{macos,windows,linux}.tsv` list where several thousand apps keep their files. `tools/known.py` builds them from Homebrew's uninstall steps, Winapp2, BleachBit, Mackup and xdg-ninja, and drops system files, folders that apps share, personal folders, keys, password stores and wallets. They are compiled into the program (about 1.5 MB as text), so nothing is fetched at run time. A match from the table is never better than "review", and `core::clean` protects its list whatever the table says. `known-files.yml` proposes a refresh once a month.
- Temporary files, crash reports and startup entries with the app's name are listed too.
- "Leftovers of removed apps" is a guess: no installed app, running program or startup item has that id or maker, or the table names an app that is not installed.
- On Linux and Windows a dry run shows the command, and on Linux the packages that would go.

## Linux
- Every step to an item is opened without following links (`O_PATH|O_NOFOLLOW`), and the action is relative to that handle.
- Linux reuses inode numbers at once, so a plan also holds the change time. A test caught a replaced file being deleted without it.
- Trash as freedesktop.org describes it, also on other disks. Bind mounts and btrfs subvolumes come from `mountinfo`.
- Desktops that give no title bar (GNOME on Wayland) get one drawn by the app.
- No AppImage: `pkexec` cannot start a program from inside one.
- Without a graphics card (llvmpipe) the app stops its animations; drawing them took two processor cores.
- With Mesa 22.3's software renderer (Debian 12 without a graphics card) the window stayed black; with Debian 13 and current Fedora it draws.

## Website
`site/build.py` puts the pages into one frame, fills in the version and the table counts, and fails on a dead link. Plain HTML and CSS, no scripts. `site.yml` uploads `site/dist` to the Cloudflare Pages project `alpona` from main.

## Releases
A tag `v*` runs `release.yml`: it builds on five machines (macOS universal, Linux and Windows on x64 and Arm) and makes a **draft** release with checksums. A person publishes it. Then `microsoft-store.yml` bundles for the Store, and within an hour a workflow in `dizitart/homebrew-tap` puts the version and checksum into its cask. Nothing is signed yet.

## Updates
`core::update` asks GitHub's `releases/latest` through the system's `curl`, so no HTTP or TLS library is built in. Nothing is downloaded before the user presses Update. The file must match the SHA-256 in GitHub's answer; without one it is not offered. That proves the file is the one GitHub holds, not who made it: signing (M8) would.

| Copy | How it is replaced |
|---|---|
| `.app` in a folder the user may change | unpacked beside it, signature and version checked, swapped, old one put back on failure |
| Windows installer | the new installer with `/SILENT /UPDATE=1`, once Alpona has quit |
| `.deb`, `.rpm` | `apt-get` or `rpm` through `pkexec` |
| single Linux program in a folder the user may change | same as the `.app`, as one file |
| Microsoft Store | never; the Store does it |
| anything else | the download page |

This is the one exception to "only `core::clean` moves or removes files", and it touches only Alpona's own program, its download and the folder it unpacks into. Dry run does not stop it. To try a packaged update, build with `ALPONA_TEST_FEED=http://127.0.0.1:port/latest.json`; finished apps ignore any such setting.

## Microsoft Store
An unsigned `.msix`, because the Store signs those itself but wants a bought certificate on a `.exe`. The package switches off the redirection of AppData and the registry, which would otherwise hide what Alpona puts back. Steps and texts: `packaging/store/GUIDE.md`.

## Windows
- Deletes go through a handle opened without sharing deletion, checked by volume and file number. Junctions are removed, never entered.
- Recycle Bin through the shell, then the item is found again by its file number so it can be restored.
- Administrator items: UAC starts `alpona __admin` once and the answer returns through a named pipe.
- Built with the GNU target from a Mac or Linux, GPUI's shaders come from `vkd3d-compiler` (`GPUI_SHADERS_DIR`). CI uses Microsoft's tools.
- Wine runs the tests but shows no GPUI window. Wine is also more lenient than Windows (it takes `/` in `mklink`), so trust only runs on real Windows.
