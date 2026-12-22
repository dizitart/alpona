# HANDOFF: Alpona

## State
Planning done, no app code yet. Repo is local only, nothing pushed. Name, GPUI and the feature list are decided (reasons in ARCHITECTURE.md).

GPUI 0.3.0 was tried on this Mac with a throwaway ring-map spike and passed. Rust 1.99.1 could build it only with an unstable-feature override; real work needs 1.100+.

## Open questions for the human
- Update Rust with `rustup update stable`?
- Trademark search for "Alpona" (not done). `alpona.dev` returned no registration on 2026-12-22; `.com` and `.app` are taken.
- OK to create `github.com/dizitart/alpona` (private until M8)?

## Next action
M0: after the Rust update, create the workspace and CI, then run Spike A (root helper and Full Disk Access) first, because it is the largest unknown.

## Log
- 2026-12-22: Name chosen, GPUI checked with a spike, plan and architecture written.
