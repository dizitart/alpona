# HANDOFF: Alpona

## State
macOS app 0.1.0 is built and installed at `/Applications/Alpona.app` (ad-hoc signature). Linux and Windows versions are built from the same code. Repo is local only, nothing pushed. All eight pages exist: map, Smart Scan, large and old, duplicates, apps, startup items, maintenance, history. Milestone status, with gaps, is in PLAN.md.

- Tests: `cargo test --workspace` (29 on the Mac; 26 on Linux; 21 on Windows). Page pictures: `ALPONA_SHOTS=dir ALPONA_ROOT=folder cargo run --release -F shots`.
- Test builds in `target/packages` (not in git): `.deb`, `.rpm`, `.tar.gz` for Arm, and `alpona.exe` for x64. Scripts: `packaging/linux.sh`, `packaging/windows.ps1`.
- `alpona leftovers` lists files of apps that are gone (282 on this Mac; a guess, so review them).
- Install again: `packaging/mac.sh`, quit Alpona, then `ditto target/Alpona.app /Applications/Alpona.app`.
- Data: `~/Library/Application Support/Alpona` (`history.jsonl`; `dry-run-off` exists only when dry run is off).
- Measured on the M2 Pro: window in about 200 ms, CPU 0 in the background and 3 to 4% of a core in front (animation), 45 MB before a scan, whole disk (3.5 million files) in 23.5 s.

**Never run for real:** the administrator path, startup on/off, maintenance tasks, freeing purgeable space on a real disk, Full Disk Access, VoiceOver, removing real user files. The real window opened, but was not clicked through; the flow is covered by off-screen tests.

**Linux** was tested only in containers (X11 pictures, Wayland start). `pkexec` was replaced by a stand-in there. **Windows** was tested only under Wine: 20 of 21 tests; `recycle_bin_and_back` needs a real Recycle Bin, UAC and the window itself are untested.

**Watch:** `every_page_draws` failed once early on. The running-app check was narrowed and it has passed since, but the cause was not proven.

## Open questions for the human
- Turn on Full Disk Access for Alpona. With an ad-hoc signature it may be needed again after each reinstall.
- Does the new look (2026-12-23) work for you? (M3 asks for approval.)
- Trademark search for "Alpona" (not done).
- OK to create `github.com/dizitart/alpona`? CI has never run, and it is the quickest way to test on real Windows.

## Next action
With the owner present: grant Full Disk Access, scan the disk, review a Smart Scan dry run, then run one small real cleanup and one administrator item (M4 and M5 Verify).

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
- 2026-12-22: Built the macOS app (M1 to M7 code), tested, packaged and installed 0.1.0.
- 2026-12-23: Redrew the interface: a colour scene and flower per page, animation, app icons. Reinstalled.
- 2026-12-23: Purgeable and hidden space in Maintenance.
- 2026-12-23: Leftovers after uninstalling on all systems; Linux and Windows versions, packages and CI file. Reinstalled on the Mac.
