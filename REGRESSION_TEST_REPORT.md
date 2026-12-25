# Regression Test Report

Updated: 2026-12-25

## PR #285 merge

- Branch: `integration/pr220-review`
- Merge commit: `93adf7a58a4e6607f971e6e9ffe270dde453525b`; pushed to fork remote.
- `cargo check --locked --all-targets`: passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `cargo test --locked --lib`: 628 passed, 0 failed, 3 ignored.
- `cargo test --locked --test control_suite --test cli_suite --test contracts_suite`: control 210 passed; CLI 81 passed; contracts 52 passed.
- Transcript event test: passed; covers draft/final, ignored wake-word/empty/not-addressed events, headless path, and stop transcript.
- Turkish all-catalog slot check: passed.

The first full all-target test run found only a Turkish `StatusPausedError` placeholder mismatch (627 passed, 1 failed, 3 ignored). Both Unicode and ASCII Turkish strings were corrected; the library suite and changed integration suites then passed. Full all-target tests were not rerun after that localized correction.

## Prior GitHub run

Run: https://github.com/Rilan-Dev/DeskDive/actions/runs/51665942133

- Linux and Windows failed at Clippy on the lazy `then` and unnecessary slice; both were corrected.
- macOS was cancelled.
- Formatting/installer passed.

No Actions run is associated with merge commit 93adf7a. Local results are not cross-platform CI acceptance.
