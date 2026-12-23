# Contributing to Alpona

Thanks for looking. Alpona deletes files, so changes that touch deletion are read very closely. Everything else is easy.

## Get started

Install what the [README](README.md#build-it-yourself) lists for your system, then:

```sh
cargo run -p alpona              # the app; dry run is on
cargo run -p alpona -- junk      # the same program in a terminal
cargo test --workspace
```

Before you push:

```sh
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

`crates/core` holds everything that scans, matches and removes. `crates/app` holds the window (GPUI) and the terminal commands. [ARCHITECTURE.md](ARCHITECTURE.md) explains the design.

## Rules that protect people's files

- Only `core::clean` removes or moves files. Do not call `remove_file`, `remove_dir_all` or `trash::delete` anywhere else.
- Tests delete only inside a temporary folder that they created.
- A new cleanup rule needs a test for what it must **not** match.
- Never read a file that exists only in the cloud. Reading it downloads it.
- `core` does not depend on GPUI.

## Add a cleanup rule

Rules are in [`rules/*.toml`](rules), one file per system. Give each a level: `safe` if the app makes the file again by itself, `review` if removing it costs something, `careful` if it cannot be made again. If you are not sure, choose the higher one.

## Correct the known-files table

Do not edit `rules/known/*.tsv` by hand; the next refresh would undo it. If an entry is wrong, change the filters in [`tools/known.py`](tools/known.py). If an app is missing, the best place is the project the table comes from, so that everyone gets it: see [the sources](rules/known/README.md).

## Report a problem

Say which system you use, what `alpona --version` prints, what you did and what happened. Please replace private file names.

By contributing you agree that your work is published under GPL-3.0-or-later.
