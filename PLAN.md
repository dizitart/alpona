# PLAN: Alpona

The ordered build plan. Design and reasons: ARCHITECTURE.md. `[H]` = only the owner can do it. Each milestone's **Verify** must pass before the next starts. Targets are goals to be measured, not results.

## Status
"Built" means the code exists and its tests pass. No milestone is done until its whole **Verify** line has been run.

| # | Milestone | Status |
|---|---|---|
| M0 | Toolchain, workspace, risk spikes | CI runs on five machines (see HANDOFF for its state); GPUI draws on all three systems; trademark search open |
| M1 | Scan engine on macOS + CLI | built; totals match `du`; 4x-speed check on the home folder not done as specified |
| M2 | Clean engine: dry run, Trash, protection, log | built, tests pass; no crash-in-mid-run test |
| M3 | App shell and disk map | built; redrawn 2026-12-23 after the owner rejected the first look, approval open; idle CPU is 3 to 4% in front by choice; not tried with VoiceOver |
| M4 | Junk cleanup + Smart Scan (macOS) | built; only dry runs on real files; owner review open |
| M5 | Full access: system folders through the helper | built with an administrator prompt instead of a helper; never run as root; no security review |
| M6 | Large and old files, duplicates | built, tests pass |
| M7 | Uninstaller, startup items, maintenance (macOS) | built, with leftovers by identity, by table of known files and by name; never tried on real apps, startup items or tasks on a Mac |
| M8 | macOS 1.0 release | public repository, site, README, universal `.dmg`, updating from inside the app; 0.2.0 and 0.3.0 published unsigned; Homebrew cask in `dizitart/tap`; no signing |
| M9 | Windows | built; all tests pass on x64 and Arm; tried on a real Windows 11 Arm desktop: installer, scan of 490,000 files, Smart Scan, uninstall, leftovers to the Recycle Bin and back; updating by click on x64 and Arm; Store package opens on x64, not submitted; UAC path untried, app icons not shown, no MFT, winget or signing |
| M10 | Linux | built; all tests pass; tried on a real Ubuntu 26.04 Arm desktop (Wayland): scan, Apps, leftovers to Trash and back, password prompt up to cancelling; updating the `.deb`, `.rpm` and single program; `.deb` and `.rpm` also install on Debian 13 and Fedora in containers; privileged removal and btrfs untried |
| M11 | Similar photos, tray monitor | planned |

macOS ships first because it is the daily-use platform. CI builds and tests the core on all three systems from M0, so ports do not start from zero.

## M0: Toolchain, workspace, risk spikes
- [H] `rustup update stable` (GPUI 0.3 does not build on the installed 1.99.1; needs 1.100+).
- Cargo workspace: `crates/core`, `crates/app`. `Cargo.lock` committed, GPUI pinned with `=`. GitHub Actions: fmt, clippy, tests on macOS, Windows, Linux.
- Spike A, privilege: can a root helper read and delete in TCC-protected and root-owned folders when the user gave the *app* Full Disk Access? Try an `SMAppService` daemon and a one-shot elevated child. This is the largest unknown.
- Spike B, scan: `getattrlistbulk` walker against `du` on the same folders.
- Spike C, GPUI: open the ring map on Windows and Linux (x11 and Wayland), and read it with VoiceOver.
- [H] Trademark search for "Alpona"; decide whether to register `alpona.dev`; approve creating `github.com/dizitart/alpona`.

**Verify:** CI green on three systems; each spike has a written answer in ARCHITECTURE.md. If Spike C fails on a platform, the UI falls back to egui before any real UI exists.

## M1: Scan engine on macOS + CLI
- Parallel walker using `getattrlistbulk`; arena tree; live totals; cancel at any time.
- Correct sizes: allocated bytes, hard links counted once, firmlinks not double counted, other volumes not entered, symlinks never followed, cloud placeholders never downloaded.
- Unreadable folders are listed with the reason, never silently skipped.
- `alpona scan <path> [--json]`.

**Verify:** a fixture with hard links, clones, sparse files, symlink loops, unreadable folders and non-UTF-8 names gives exact expected totals; on a quiet folder, total equals `du` to the byte; home folder scan at least 4x faster than `du` (median of 5 warm runs); memory under 250 MB on a 2-million-file volume.

## M2: Clean engine
Built before any UI can call it, because this is the part that can destroy data.
- One path for everything: selection -> **CleanPlan** -> review -> execute. No code outside `core::clean` removes anything.
- **Dry run** makes the same CleanPlan and stops there: every path, reason, size, bytes really freed, destination (Trash or permanent), and what would be refused and why. Export as JSON or CSV.
- Execute accepts only a reviewed plan, re-checks each item's identity just before acting, and skips anything that changed.
- Trash by default; permanent only when chosen per run. Built-in protection list that no rule or setting can override.
- Append-only log of every run; restore from Trash where the system allows.
- `alpona clean --plan <file>` prints a dry run; `--execute` is required to act.

**Verify:** tests, only inside temp folders: dry run leaves the tree byte-identical; the executed set equals the dry-run set; a file swapped for a symlink between review and execute is refused; every protected path is refused, including through symlinks, `..`, case changes and firmlinks; a crash mid-run leaves a log that says exactly what was done; a trashed item restores to its place.

## M3: App shell and disk map
- Mock first: map, review sheet and Smart Scan in light and dark. **[H] owner approves the look before it is coded.**
- Drive picker with capacity bars, then the ring map that draws itself outward as the scan runs.
- Hover to inspect, click to go in, click the centre to go back, breadcrumb, Quick Look, reveal in Finder, search, sortable list beside the map.
- **Collector**: drag or press Space to gather items, then Review, which opens the dry run.
- Hidden space shown as its own segment, split into snapshots, purgeable and unreadable where known.
- Dry-run switch in the title bar, **on at first launch**. While on, the app cannot delete.
- Full keyboard use, screen-reader labels, reduced motion, colour never the only signal.

**Verify:** 3,000 segments animate at the display's refresh rate; idle CPU 0% in the background and under 5% in front; first window under 500 ms; app memory without scan data under 100 MB; whole flow done by keyboard alone and once with VoiceOver; owner approves.

## M4: Junk cleanup + Smart Scan (macOS)
- Rules are data (`rules/macos.toml`), each with an id, paths, age limit, plain-language explanation and a safety level: *safe* (rebuilt automatically), *review*, *careful* (never preselected).
- Categories: user caches and logs, browser caches, Trash on all volumes, old downloads and installers, Xcode and simulator data, package-manager caches (Homebrew, npm, cargo, pip, Gradle), project build folders (`node_modules`, `target`), old iPhone backups, Mail downloads, Docker data (through Docker's own prune).
- Warn when the owning app is running and skip its files.
- Smart Scan: one button that runs junk, large files and the hidden-space check, and ends at a dry run.

**Verify:** each rule has a fixture test for what it matches *and what it must not*; owner reviews a dry run on the real Mac [H], then a real run, and the listed apps still open and work; free space gained is within 5% of the promise once the Trash is emptied.

## M5: Full access
- First-run guide to Full Disk Access with a live check that it was granted.
- Helper in the form Spike A chose, asked for only when a chosen item needs it. It accepts typed requests, never commands, and re-checks protection itself.
- System caches and logs, other users' folders, local Time Machine snapshots (through `tmutil`).

**Verify:** with access on, a whole-disk scan lists nothing unreadable except what macOS itself seals; helper tests reject forged callers, protected paths and changed files; `/code-review` plus a security review of the helper with no open findings.

## M6: Large and old files, duplicates
- Large and old: filter by size, kind and last-opened date.
- Duplicates: group by size, then hash the first and last blocks, then full BLAKE3. Hard links are not duplicates; clones are marked "frees nothing".
- One copy in each group is always kept, enforced in the clean engine.

**Verify:** fixture with near-duplicates, clones and hard links gives exact groups; property test: no selection can remove every copy; cloud placeholders are never read.

## M7: Uninstaller, startup items, maintenance (macOS)
- Uninstaller: app plus leftovers matched by bundle id and group container; matches by name only are shown as *careful*. Also find leftovers of apps already gone. App reset (remove data, keep app).
- Startup items: list login items, launch agents and daemons with who owns them; turn off and on again.
- Maintenance: flush DNS, rebuild Launch Services, reindex Spotlight. Each says what it does and when it helps.
- Privacy: browser history, cookies and recent-item lists, always *careful*.

**Verify:** install, use and uninstall 5 real apps, comparing the disk before and after; no file of another app by the same vendor is touched; every startup change can be undone.

## M8: macOS 1.0 release
- [H] Apple Developer ID signing and notarisation. Universal `.dmg` and a Homebrew cask.
- README with screenshots, CONTRIBUTING (how to add a rule), SECURITY, privacy statement: no telemetry, no account, no network use except looking for a new version.
- [H] A week of daily use by the owner; [H] make the repo public and publish.

**Verify:** a clean Mac installs, scans, dry-runs and cleans with no security warning; download under 20 MB; no network connection seen during a full session except the look for a new version.

## M9: Windows
- NTFS: read the Master File Table directly when elevated; otherwise, and on other file systems, a normal parallel walk.
- Rules: temp folders, Windows Update cache, thumbnails, crash dumps, browser and developer caches, Recycle Bin. `WinSxS` only through DISM.
- Uninstall through each app's registered uninstaller, then leftovers. Startup items. Elevated helper via UAC.
- winget and a signed installer [H].

**Verify:** M1, M2, M4 and M6 checks pass on Windows; MFT and normal walk agree on the same volume; junctions, OneDrive placeholders and long paths are covered by fixtures.

## M10: Linux
- Walk with `statx`; correct on ext4, btrfs and xfs; skip `/proc`, `/sys` and other virtual file systems.
- Rules: XDG caches, freedesktop Trash, journal (through `journalctl`), package caches (through apt, dnf or pacman), old Flatpak and Snap versions through their own tools.
- Uninstall through the package manager. Autostart entries and systemd user units. Helper via polkit.
- `.deb`, `.rpm`, `.tar.gz`. No AppImage: `pkexec` cannot start from it. No Flatpak build: its sandbox blocks whole-disk access.

**Verify:** M1, M2, M4 and M6 checks pass on Ubuntu and Fedora, on X11 and Wayland; a btrfs volume with snapshots reports honest freed bytes.

## M11: Similar photos, tray monitor
- Similar photos by perceptual hash, best shot suggested, nothing preselected.
- Tray or menu-bar item: free space, a low-space alert, Smart Scan. Off by default.

**Verify:** no false group in a labelled set of 500 photos at the default setting; tray idle CPU 0% and memory under 40 MB.

## CleanMyMac and DaisyDisk features, and where they went
| Feature | Where |
|---|---|
| DaisyDisk ring map, collector, hidden space, fast scan | M1, M3 |
| DaisyDisk administrator scan | M5 |
| Smart Care | Smart Scan, M4 |
| System junk, Trash bins, Xcode and developer junk | M4 |
| Space Lens | M3 |
| Large and old files, duplicates, downloads | M4, M6 |
| Similar images, menu-bar monitor | M11 |
| Uninstaller, leftovers, login items, maintenance, privacy | M7 |
| Malware removal, updating other apps | left out (owner, 2026-12-22) |

## Out of scope
- Malware scanning and updating other apps (owner's decision).
- "Free up RAM": the system manages this better, and it slows apps down.
- Secure shredding: not reliable on SSDs. Full-disk encryption is the real answer.
- Stripping languages or architectures from apps: breaks code signatures.
- Registry cleaning on Windows: real risk, no measurable gain.
- Turning off SIP or changing the sealed macOS system volume.
- Mac App Store: its sandbox prevents whole-disk access.
- Cloud-account cleanup, scheduled automatic deletion, translations: revisit after 1.0.
