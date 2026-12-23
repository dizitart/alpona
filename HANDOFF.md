# HANDOFF: Alpona

## State
Version 0.1.0 is public at `github.com/dizitart/alpona`. The tag `v0.1.0` makes a draft release; nothing is published. All eight pages exist on macOS, Linux and Windows. Milestone status, with gaps, is in PLAN.md.

- **Build and test:** `cargo test --workspace`. Page pictures: `ALPONA_SHOTS=dir ALPONA_ROOT=folder cargo run --release -F shots`.
- **Packages** land in `target/dist`: `packaging/mac.sh universal` (dmg, zip), `packaging/linux.sh` (deb, rpm, tar.gz), `packaging/windows.ps1` (zip, setup.exe with Inno Setup).
- **Workflows:** `build.yml` on every push (macOS, Linux and Windows, x64 and Arm); `release.yml` on a tag `v*` makes a draft release; `site.yml` builds the site and uploads it from main once its two secrets exist; `known-files.yml` refreshes the known-files tables each month on a branch.
- **Leftovers:** `rules/known` (from `tools/known.py`) plus identity and name. Always "review" at best.
- **Site:** `python3 site/build.py`, output `site/dist`, project `alpona` on Cloudflare Pages. `TESTED` in build.py is the list on the download page; keep it true.
- **Install on the Mac:** `packaging/mac.sh`, quit Alpona, then copy `target/Alpona.app` over `/Applications/Alpona.app`.

**Tested in virtual machines on 2026-12-23:** Ubuntu 26.04 Arm and Windows 11 Arm, both from scan to putting a leftover back. Under heavy load the Windows machine refuses new SSH logins; keep one connection open (`ssh -M`) and reuse it. Windows apps show a letter instead of their icon.

**Never run for real:** the administrator path on any system, startup on/off, most maintenance tasks, freeing purgeable space on a real disk, screen readers.

**Watch:** `every_page_draws` failed once early on and has passed since; the cause was not proven.

## Open questions for the human
- Add the secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` on GitHub, run the Site workflow, then add the domain `alpona.dizitart.com` to the Pages project `alpona`.
- Push `dizitart_com` once that site answers: the listing is committed there, not pushed, and links to the site.
- Signing certificates for macOS and Windows; without them both systems warn.
- Trademark search for "Alpona" (not done).

## Next action
Once the site is up: read the draft release 0.1.0 on GitHub, publish it, and change Alpona to "Available" in `dizitart_com/lib/site-data.ts`.

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
- 2026-12-22: Built the macOS app (M1 to M7 code), tested, packaged and installed 0.1.0.
- 2026-12-23: Redrew the interface: a colour scene and flower per page, animation, app icons. Reinstalled.
- 2026-12-23: Purgeable and hidden space in Maintenance.
- 2026-12-23: Leftovers after uninstalling on all systems; Linux and Windows versions, packages and CI file.
- 2026-12-23: Known-files tables, Arm Linux and Windows tested in virtual machines, public repository, site and manual, release workflows.
