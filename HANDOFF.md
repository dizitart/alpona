# HANDOFF: Alpona

## State
macOS app 0.1.0 is built and installed at `/Applications/Alpona.app` (ad-hoc signature). Repo is local only, nothing pushed. All eight pages exist: map, Smart Scan, large and old, duplicates, apps, startup items, maintenance, history. Milestone status, with gaps, is in PLAN.md.

- Tests: `cargo test --workspace` (24). Page pictures: `ALPONA_SHOTS=dir ALPONA_ROOT=folder cargo run --release -F shots`.
- Install again: `packaging/mac.sh`, quit Alpona, then `ditto target/Alpona.app /Applications/Alpona.app`.
- Data: `~/Library/Application Support/Alpona` (`history.jsonl`; `dry-run-off` exists only when dry run is off).
- Measured on the M2 Pro: window in about 200 ms, CPU 0 in the background and 3 to 4% of a core in front (animation), 45 MB before a scan, whole disk (3.5 million files) in 23.5 s.

**Never run for real:** the administrator path, startup on/off, maintenance tasks, Full Disk Access, VoiceOver, removing real user files. The real window opened, but was not clicked through; the flow is covered by off-screen tests.

**Watch:** `every_page_draws` failed once early on. The running-app check was narrowed and it has passed since, but the cause was not proven.

## Open questions for the human
- Turn on Full Disk Access for Alpona. With an ad-hoc signature it may be needed again after each reinstall.
- Does the new look (2026-12-23) work for you? (M3 asks for approval.)
- Trademark search for "Alpona" (not done).
- OK to create `github.com/dizitart/alpona`? CI has never run.

## Next action
With the owner present: grant Full Disk Access, scan the disk, review a Smart Scan dry run, then run one small real cleanup and one administrator item (M4 and M5 Verify).

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
- 2026-12-22: Built the macOS app (M1 to M7 code), tested, packaged and installed 0.1.0.
- 2026-12-23: Redrew the interface: a colour scene and flower per page, animation, app icons. Reinstalled.
