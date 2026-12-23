# Alpona

Resuming work: read `HANDOFF.md`, then `PLAN.md`, before anything else. Update `HANDOFF.md` before the session ends.

Cross-platform disk map and cleaner in Rust (GPUI). Design: `ARCHITECTURE.md`. Licence: GPL-3.0-or-later.

## Rules that protect users' data
- Only `core::clean` may remove or move files; `core::update` may replace Alpona's own program and nothing else. Never call `remove_file`, `remove_dir_all` or `trash::delete` anywhere else.
- Tests delete only inside a temp folder they created. Never run `--execute` on a real folder unless the owner asked for that exact run.
- A new cleanup rule needs a test for what it must NOT match.
- Never read a cloud placeholder file; it triggers a download.
- `core` must not depend on GPUI.
