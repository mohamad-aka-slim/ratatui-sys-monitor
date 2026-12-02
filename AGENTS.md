# AGENTS.md

## Project shape

- Library (`src/lib.rs`) + thin binary (`src/main.rs`). The whole product is a local, read-only TUI; there is no database, server, API, auth, or network code.
- Rust edition 2024 / MSRV 1.95 (`sysinfo` 0.40 requires it). Direct deps: `ratatui 0.30.2`, `sysinfo 0.40.4`. `Cargo.lock` is committed; `target/` is ignored.
- Modules: `config` (CLI), `metrics` (all `sysinfo` access + snapshot types), `app` (UI-independent state/input), `ui` (rendering), `format` (units/sanitization), `theme` (palettes).

## Commands

- Verify with `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, `cargo build --release`. The crate is warning-free; keep it that way.
- `cargo run` opens a blocking full-screen TUI. Do not run it in non-interactive sessions; use `--help`, `--version`, or `cargo run --example preview` (renders panels to stdout via `TestBackend`).
- `cargo test` includes a live sysinfo smoke test that needs the local OS and sleeps for `MINIMUM_CPU_UPDATE_INTERVAL` (~200 ms).

## Invariants

- Only `src/metrics.rs` may use `sysinfo` types. Keep UI/app logic on `Snapshot`/`ProcessInfo` structs.
- Sanitize every OS-provided or user-provided string with `format::sanitize_text` before rendering. It strips escape/control and bidi characters to prevent terminal injection.
- Rendering must not mutate metrics/history. History is pushed only in `App::update_snapshot`; `ui` only mutates `TableState` scroll state.
- `lib::run` owns terminal setup/restore via `ratatui::try_init`/`ratatui::restore` (the panic hook is installed by `try_init`). Do not call crossterm init/restore manually.
- Refresh cadence is intentional: CPU/memory every tick (default 250 ms), processes 1 s, disks 5 s. Process refresh uses `refresh_processes_specifics` with `without_tasks()`; keep expensive fields out unless the UI uses them.
- UI must handle empty snapshots, tiny terminals (<40×10), and unavailable metrics without panicking. Avoid `unwrap`/`expect` in production paths.

## Tests

- Unit tests live beside modules; render tests use `ratatui::backend::TestBackend`; CLI tests are in `tests/cli.rs` and invoke the built binary with `CARGO_BIN_EXE_...`.
- Add regression tests for key handling, filtering/sorting, sanitization, formatting, and any new rendered state. CI runs fmt, clippy (`-D warnings`), tests, and a release build on Linux/macOS/Windows.
