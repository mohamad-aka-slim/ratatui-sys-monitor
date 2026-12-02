//! `ratatui-sys-monitor` — a read-only terminal system monitor.
//!
//! The crate is split into a small binary entry point and this library so that
//! state transitions, formatting, and rendering can be tested without opening
//! a real terminal.

pub mod app;
pub mod config;
pub mod format;
pub mod metrics;
pub mod theme;
pub mod ui;

use std::io;
use std::time::Instant;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

use crate::app::App;
use crate::config::Config;
use crate::metrics::Collector;

/// Runs the interactive TUI until the user quits.
///
/// Metrics are initialized before the terminal is switched to the alternate
/// screen, so a collector failure produces a normal CLI error instead of a
/// broken terminal session. `ratatui::try_init` installs the panic hook that
/// restores the terminal; callers must not initialize crossterm manually.
pub fn run(config: Config) -> io::Result<()> {
    let collector = Collector::new(&config).map_err(io::Error::other)?;
    let mut terminal = ratatui::try_init()?;
    let result = run_loop(&mut terminal, config, collector);
    ratatui::restore();
    result
}

fn run_loop(
    terminal: &mut ratatui::DefaultTerminal,
    config: Config,
    mut collector: Collector,
) -> io::Result<()> {
    let mut app = App::new(collector.snapshot().clone(), config);
    let mut last_tick = Instant::now();

    while app.running {
        terminal.draw(|frame| ui::render(frame, &mut app))?;

        let timeout = app.tick_rate().saturating_sub(last_tick.elapsed());
        if event::poll(timeout)?
            && let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            app.handle_key(key);
        }

        if last_tick.elapsed() >= app.tick_rate() {
            let now = Instant::now();
            if !app.paused {
                collector.refresh(now);
                app.update_snapshot(collector.snapshot().clone());
            }
            last_tick = now;
        }
    }

    Ok(())
}
