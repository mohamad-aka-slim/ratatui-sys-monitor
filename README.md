# Ratatui Sys Monitor

A fast, read-only terminal system monitor for CPU, memory, disks, and processes. It is a single native binary built with Rust, [Ratatui](https://ratatui.rs/), and [sysinfo](https://github.com/GuillaumeGomez/sysinfo).

Ratatui Sys Monitor is intentionally local and read-only: it makes no network requests, writes no files, and has no authentication or remote API surface.

## Features

- Live global and per-core CPU usage with a rolling sparkline.
- Physical/logical core count and CPU frequency when the OS exposes it.
- RAM and swap gauges with usage percentages.
- Disk capacity, free space, filesystem, and usage bars.
- Process table with CPU, memory, state, PID, and executable/command details.
- Process filtering by name or PID, sortable by CPU, memory, name, or PID.
- Pause/resume, three color themes, keyboard help, and clear empty/error states.
- Responsive layout for standard and narrow terminals (minimum 40×10).
- Sanitizes host names, process names, command lines, and mount points before rendering, preventing terminal escape-sequence injection.

## Installation

Requires Rust 1.95 or newer (edition 2024; `sysinfo` currently requires 1.95).

```sh
git clone <repository-url>
cd ratatui-sys-monitor
cargo install --path .
```

Or build an optimized binary directly:

```sh
cargo build --release
# Linux/macOS: ./target/release/ratatui-sys-monitor
# Windows:     .\target\release\ratatui-sys-monitor.exe
```

## Usage

```sh
ratatui-sys-monitor
```

The application uses the terminal's alternate screen and restores it on exit. Press `q`, `Esc`, or `Ctrl+C` to quit.

```text
ratatui-sys-monitor [OPTIONS]

-h, --help                     Print help and exit
-V, --version                  Print the version and exit
    --tick-ms <MS>             UI/metrics refresh interval (default: 250)
    --process-interval-ms <MS> Process refresh interval (default: 1000)
    --disk-interval-ms <MS>    Disk refresh interval (default: 5000)
    --theme <NAME>             default, high-contrast, or mono
```

Intervals must be between 100 and 10,000 ms.

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Tab` / `Shift+Tab` | Switch panels |
| `1` / `2` / `3` | Overview / Processes / Disks |
| `↑` `↓` / `PageUp` / `PageDown` | Move process selection |
| `Home` / `End` | First / last process |
| `Space` | Pause / resume metrics |
| `s` / `r` | Cycle process sort / reverse order |
| `/` | Filter processes (live, by name or PID) |
| `Enter` / `Esc` while filtering | Apply / clear filter |
| `x` | Clear the process filter |
| `t` | Cycle color theme |
| `?` | Toggle help |
| `q` / `Esc` / `Ctrl+C` | Quit |

## Architecture

The crate has a library (`src/lib.rs`) and a thin binary (`src/main.rs`), so state and rendering can be tested without a live terminal.

| Module | Responsibility |
| --- | --- |
| `src/config.rs` | CLI parsing, validation, help text |
| `src/metrics.rs` | The only module that touches `sysinfo`; produces terminal-safe `Snapshot` values |
| `src/app.rs` | UI-independent state, keyboard handling, history, sorting/filtering |
| `src/ui.rs` | Pure rendering from `App` state; table scroll state is the only mutation |
| `src/format.rs` | Byte/duration formatting, usage bars, input sanitization |
| `src/theme.rs` | Semantic palettes and utilization thresholds |

The event loop lives in `src/lib.rs`. CPU and memory refresh every tick (250 ms by default), processes every second, and disks every five seconds. Process refreshes explicitly omit tasks, disk usage, GPU, and environment data that the UI does not display.

`lib::run` initializes metrics before entering the alternate screen, then uses `ratatui::try_init`/`ratatui::restore` for terminal setup and restoration (including a panic hook). Do not add manual crossterm init/restore calls.

### Development preview

Render every panel to stdout without opening a TUI:

```sh
cargo run --example preview
```

This is useful on remote servers and in CI where an interactive terminal is unavailable.

## Testing and quality gates

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release
```

The test suite covers:

- CLI parsing and subprocess-level `--help`, `--version`, and invalid-argument behavior.
- Sorting, filtering, selection clamping, pause/theme/help state, and history bounds.
- Sanitization of control characters, escape sequences, and bidirectional overrides.
- Formatting helpers and zero-division edge cases.
- Rendering every panel, empty states, help overlay, and the minimum-terminal fallback through `TestBackend`.
- A live collector smoke test (uses the local OS and takes roughly 200 ms).

## Security and privacy

- Read-only: the application does not kill processes or modify the system.
- No network access, telemetry, or file writes.
- No environment variables, credentials, or secrets are required.
- No `unsafe` code.
- Untrusted OS strings are sanitized before display. C0/C1 control characters and Unicode bidirectional controls are removed, which prevents terminal escape injection and spoofing.
- If the local OS denies access to a metric, the UI shows a warning or an explicit unavailable state instead of panicking.

## Platform notes

- Windows, macOS, and Linux are supported through `sysinfo`.
- Load-average values are shown only on platforms that provide them.
- Swap may be absent or zero-sized; the UI reports that explicitly.
- Physical core counts and CPU frequency are shown when the OS exposes them.
- A real terminal at least 40×10 is required. In non-interactive environments, use `--help`, `--version`, or the preview example.

## Limitations

- Monitoring only; there is no process termination or configuration persistence.
- No historical storage across sessions; sparklines cover the current session only.
- No network, GPU temperature, or per-disk I/O charts yet.
- The CLI is intentionally small and uses no configuration file.
