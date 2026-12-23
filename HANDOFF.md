# HANDOFF: Alpona

## State
Version 0.2.0 is published at `github.com/dizitart/alpona`; it is the first public release. Milestone status, with gaps, is in PLAN.md.

- **Build and test:** `cargo test --workspace`. Page pictures: `ALPONA_SHOTS=dir ALPONA_ROOT=folder cargo run --release -F shots`.
- **Packages** land in `target/dist`: `packaging/mac.sh universal` (dmg, zip), `packaging/linux.sh` (deb, rpm, tar.gz), `packaging/windows.ps1` (zip, setup.exe, msix for the Store).
- **Release:** raise the version in `Cargo.toml`, push a tag `v*`, read the draft on GitHub, publish it. Installed copies then offer it.
- **Updates:** `core::update`, described in ARCHITECTURE.md. A test build takes `ALPONA_TEST_FEED`; never publish one.
- **Microsoft Store:** `packaging/store/GUIDE.md`. `microsoft-store.yml` runs after each published release and only bundles until its secrets exist.
- **Pictures:** `packaging/store/art.py`. The Store screenshots show Alpona on a GitHub Windows machine with made-up files.
- **Site:** `python3 site/build.py`, output `site/dist`, uploaded by `site.yml` to `https://alpona.pages.dev`. `TESTED` in build.py is the list on the download page; keep it true.
- **Install on the Mac:** `packaging/mac.sh`, quit Alpona, then copy `target/Alpona.app` over `/Applications/Alpona.app`.

**Updating was tested on 2026-12-23** from 0.1.9 to 0.2.0: Mac app, Linux program (Ubuntu Arm), `.deb` (Ubuntu 24.04) and `.rpm` (Fedora) in containers without the password window, Windows installer by clicking on x64 and Arm.

**Never run for real:** the administrator path on any system, startup on/off, most maintenance tasks, freeing purgeable space on a real disk, screen readers, putting files back from the Store package.

**Watch:** `every_page_draws` failed once early on and has passed since; the cause was not proven. Under heavy load the Windows VM refuses new SSH logins; keep one connection open (`ssh -M`).

## Open questions for the human
- DNS: add a CNAME `alpona` to `alpona.pages.dev` (proxied) in the zone dizitart.com. The GitHub token may not edit DNS; the domain is already added to the Pages project.
- Then push `dizitart_com`: the listing is committed there and links to that address.
- Microsoft Store: reserve the name and make the first submission (guide), then add the four secrets and `STORE_PRODUCT_ID`.
- Signing certificates for macOS and Windows; without them both systems warn, and macOS may ask for Full Disk Access again after an update.
- Trademark search for "Alpona" (not done).

## Next action
Check that `https://alpona.dizitart.com` answers, then push `dizitart_com`.

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
- 2026-12-22: Built the macOS app (M1 to M7 code), tested, packaged and installed 0.1.0.
- 2026-12-23: Redrew the interface: a colour scene and flower per page, animation, app icons. Reinstalled.
- 2026-12-23: Purgeable and hidden space in Maintenance.
- 2026-12-23: Leftovers after uninstalling on all systems; Linux and Windows versions, packages and CI file.
- 2026-12-23: Known-files tables, Arm Linux and Windows tested in virtual machines, public repository, site and manual, release workflows.
- 2026-12-23: Updating from inside the app, Microsoft Store package, guide and workflow, artwork, first public release 0.2.0.
