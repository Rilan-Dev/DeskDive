# Regression Test Report

Updated: 2026-12-25

## Active PR #285 workspace

- Branch: `integration/pr220-review`
- Commit before merge: `52569538f1dc6e6ee3928484e99723c48a22486a`
- `cargo check --locked --all-targets`: COMPLETE / passed after resolving locale-array and test expectation gaps.
- `cargo fmt --all -- --check`: COMPLETE / passed after formatting.
- Focused transcript test: PENDING / running, no result recorded yet.
- Default and Wayland full tests: PENDING.
- Clippy: PENDING after two prior CI lints were fixed locally.

## Prior GitHub run

Run: https://github.com/Rilan-Dev/DeskDive/actions/runs/51665942133

- Linux: FAILED at Clippy. Rust 1.101 reported `src/bench.rs` unnecessary lazy evaluation and `src/models/wire/turn.rs` unnecessary slice.
- Windows: FAILED at the same two Clippy lints; tests were skipped after failure.
- macOS: CANCELLED.
- Formatting/installer: PASSED.

The two Clippy sites were corrected locally. This does not count as CI acceptance until a new run passes.
