# HANDOFF: Alpona

## State
Version 0.3.0 is published at `github.com/dizitart/alpona` (2026-12-31). Milestone status, with gaps, is in PLAN.md.

- **Build and test:** `cargo test --workspace`. Page pictures: `ALPONA_SHOTS=dir ALPONA_ROOT=folder cargo run --release -F shots`.
- **Packages** land in `target/dist`: `packaging/mac.sh universal` (dmg, zip), `packaging/linux.sh` (deb, rpm, tar.gz), `packaging/windows.ps1` (zip, setup.exe, msix for the Store).
- **Release:** raise the version in `Cargo.toml`, push the tag `v*` first, read the draft on GitHub, publish it, then push `main` (that puts the manual online). Installed copies then offer it.
- **Updates:** `core::update`, described in ARCHITECTURE.md. A test build takes `ALPONA_TEST_FEED`; never publish one.
- **Microsoft Store:** `packaging/store/GUIDE.md`. `microsoft-store.yml` runs after each published release and only bundles until its secrets exist.
- **Homebrew:** `brew install --cask dizitart/tap/alpona`, from `Casks/alpona.rb` in `dizitart/homebrew-tap` (checkout: `/Volumes/External/codebase/homebrew-tap`). The workflow `alpona.yml` there looks for a new release every hour and needs no secret. At once: `gh workflow run alpona.yml -R dizitart/homebrew-tap`.
- **Pictures:** `packaging/store/art.py`. The Store screenshots show Alpona on a GitHub Windows machine with made-up files; to take them again, push the local tag `pictures-workflow` (only in this checkout) as a branch `store-pictures` with the new version. Never publish the Mac Apps page: it lists the real apps of the Mac.
- **Site:** `python3 site/build.py`, output `site/dist`, uploaded by `site.yml` to `https://alpona.dizitart.com` (Cloudflare Pages project `alpona`). dizitart.com lists Alpona and links there. `TESTED` in build.py is the list on the download page; keep it true.
- **Install on the Mac:** `packaging/mac.sh`, quit Alpona, then copy `target/Alpona.app` over `/Applications/Alpona.app`.

**Updating was tested on 2026-12-23** from 0.1.9 to 0.2.0: Mac app, Linux program (Ubuntu Arm), `.deb` (Ubuntu 24.04) and `.rpm` (Fedora) in containers without the password window, Windows installer by clicking on x64 and Arm.

**Never run for real:** the administrator path on any system, startup on/off, most maintenance tasks, freeing purgeable space on a real disk, screen readers (only the labels were read on the Mac), the text size setting on Windows and Linux, putting files back from the Store package.

**Watch:** `every_page_draws` failed once early on and has passed since; the cause was not proven. Under heavy load the Windows VM refuses new SSH logins; keep one connection open (`ssh -M`). Its Rust (1.99) is older than Alpona needs. The desktop belongs to another account than SSH, so open windows there with a scheduled task for the signed-in user.

## Open questions for the human
- Microsoft Store: reserve the name and make the first submission (guide), then add the four secrets and `STORE_PRODUCT_ID`.
- Signing certificates for macOS and Windows; without them both systems warn, and macOS may ask for Full Disk Access again after an update.
- Trademark search for "Alpona" (not done).

## Next action
[H] Reserve the name in the Microsoft Store and make the first submission, following `packaging/store/GUIDE.md`.

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
- 2026-12-22: Built the macOS app (M1 to M7 code), tested, packaged and installed 0.1.0.
- 2026-12-23: Redrew the interface: a colour scene and flower per page, animation, app icons. Reinstalled.
- 2026-12-23: Purgeable and hidden space in Maintenance.
- 2026-12-23: Leftovers after uninstalling on all systems; Linux and Windows versions, packages and CI file.
- 2026-12-23: Known-files tables, Arm Linux and Windows tested in virtual machines, public repository, site and manual, release workflows.
- 2026-12-23: Updating from inside the app, Microsoft Store package, guide and workflow, artwork, first public release 0.2.0.
- 2026-12-23: `alpona.dizitart.com` is live; the dizitart.com listing is published.
- 2026-12-23: Homebrew cask and its workflow; the site got dark mode, questions, data for search engines, Discord and Kruftle links.
- 2026-12-23: Guides, comparison page (facts checked that day; prices age) and a light and dark switch on the site; the tap updates its own cask.
- 2026-12-31: Interface review of the whole app, its fixes and the five open choices; checked in the running Mac app and installed.
- 2026-12-31: App icons on Windows, seen in the VM; the advice on Full Disk Access corrected (macOS 27 does not list Alpona by itself).
- 2026-12-31: Sidebar and flower icons redrawn: round corners and ends, light fill.
- 2026-12-31: Released 0.3.0 with new screenshots and manual; updating from 0.2.0 tested on the Mac only.
