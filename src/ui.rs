//! Terminal rendering. All functions are pure views over [`App`] state, except
//! for the table selection offset which Ratatui manages through `TableState`.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Cell, Clear, Gauge, Padding, Paragraph, Row, Sparkline, Table, Wrap,
};

use crate::app::{App, StatusKind, Tab};
use crate::format::{
    format_bytes, format_bytes_compact, format_duration, format_percent, sanitize_text, usage_bar,
};
use crate::metrics::{DiskInfo, ProcessInfo};
use crate::theme::Theme;

const MIN_WIDTH: u16 = 40;
const MIN_HEIGHT: u16 = 10;

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        render_too_small(frame, area, app);
        return;
    }

    let [header, tabs, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(2),
    ])
    .areas(area);

    render_header(frame, header, app);
    render_tabs(frame, tabs, app);

    match app.tab {
        Tab::Overview => render_overview(frame, body, app),
        Tab::Processes => render_processes(frame, body, app),
        Tab::Disks => render_disks(frame, body, app),
    }

    render_footer(frame, footer, app);

    if app.show_help {
        render_help(frame, area, app);
    }
}

fn render_too_small(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let mut lines = vec![
        Line::from(Span::styled(
            "Ratatui Sys Monitor",
            Style::new().fg(theme.accent).bold(),
        )),
        Line::from(Span::styled(
            format!("Terminal too small: {}×{}", area.width, area.height),
            Style::new().fg(theme.warning),
        )),
    ];
    if area.height >= 2 {
        lines.push(Line::from(Span::styled(
            format!("Minimum {MIN_WIDTH}×{MIN_HEIGHT} · q quits"),
            Style::new().fg(theme.muted),
        )));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let mut spans = vec![Span::styled(
        " Ratatui Sys Monitor ",
        Style::new().fg(theme.accent).bold(),
    )];

    let separator = || Span::styled(" · ", Style::new().fg(theme.muted));
    if area.width >= 52 {
        spans.push(separator());
        spans.push(Span::styled(
            sanitize_text(&app.snapshot.hostname, 48),
            Style::new().fg(theme.text).bold(),
        ));
    }
    spans.push(separator());
    spans.push(Span::styled(
        format!("up {}", format_duration(app.snapshot.uptime_secs)),
        Style::new().fg(theme.muted),
    ));

    if area.width >= 88 {
        spans.push(separator());
        spans.push(Span::styled(
            sanitize_text(&app.snapshot.os_name, 48),
            Style::new().fg(theme.text),
        ));
    }
    if area.width >= 110 {
        spans.push(separator());
        spans.push(Span::styled(
            format!("kernel {}", sanitize_text(&app.snapshot.kernel_version, 24)),
            Style::new().fg(theme.muted),
        ));
    }
    if area.width >= 96
        && let Some(load) = &app.snapshot.load_average
    {
        let load_style = if load.one > app.snapshot.cpu.cores.len() as f64 {
            Style::new().fg(theme.warning)
        } else {
            Style::new().fg(theme.muted)
        };
        spans.push(separator());
        spans.push(Span::styled(
            format!("load {:.2} {:.2} {:.2}", load.one, load.five, load.fifteen),
            load_style,
        ));
    }
    if app.paused {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            " PAUSED ",
            Style::new()
                .bg(theme.warning)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .title(Span::styled(" System ", Style::new().fg(theme.muted)));

    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

fn render_tabs(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let mut spans = Vec::new();

    for (index, tab) in Tab::ALL.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let count = match tab {
            Tab::Processes => format!(" {}", app.snapshot.processes.len()),
            Tab::Disks => format!(" {}", app.snapshot.disks.len()),
            Tab::Overview => String::new(),
        };
        let label = format!(" {}{} ", tab.title(), count);
        let style = if *tab == app.tab {
            Style::new()
                .bg(theme.accent)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.muted)
        };
        spans.push(Span::styled(label, style));
    }

    spans.push(Span::styled(
        "   1 2 3 to jump ",
        Style::new().fg(theme.muted),
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let [status_area, keys_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);

    render_status_line(frame, status_area, app);
    render_key_hints(frame, keys_area, app, theme);
}

fn render_status_line(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let line = if app.filter_editing {
        let filter = sanitize_text(app.filter.as_str(), 80);
        let prompt = if filter.is_empty() {
            "Filter: type a process name or PID".to_string()
        } else {
            format!("Filter: {filter}")
        };
        Line::from(vec![
            Span::styled(" / ", Style::new().bg(theme.accent).fg(Color::Black).bold()),
            Span::styled(prompt, Style::new().fg(theme.accent)),
            Span::styled("   Enter apply · Esc clear", Style::new().fg(theme.muted)),
        ])
    } else if let Some(status) = &app.status {
        let color = status_color(status.kind, theme);
        Line::from(vec![
            Span::styled(
                format!(" {} ", status_icon(status.kind)),
                Style::new().fg(color).bold(),
            ),
            Span::styled(sanitize_text(&status.text, 160), Style::new().fg(color)),
        ])
    } else if let Some(warning) = app.snapshot.warnings.first() {
        Line::from(vec![
            Span::styled(" ! ", Style::new().fg(theme.warning).bold()),
            Span::styled(sanitize_text(warning, 160), Style::new().fg(theme.warning)),
        ])
    } else if app.paused {
        Line::from(Span::styled(
            " Paused · metrics are frozen — press Space to resume",
            Style::new().fg(theme.warning),
        ))
    } else {
        Line::from(vec![
            Span::styled(" ● ", Style::new().fg(theme.success)),
            Span::styled(
                format!(
                    "Live · refreshing every {} ms · {} CPU cores · {} processes",
                    app.tick_rate().as_millis(),
                    app.snapshot.cpu.cores.len(),
                    app.snapshot.processes.len()
                ),
                Style::new().fg(theme.muted),
            ),
        ])
    };

    frame.render_widget(Paragraph::new(line), area);
}

fn render_key_hints(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let hints: &[(&str, &str)] = if app.show_help {
        &[("?", "close help"), ("q", "quit")]
    } else if app.filter_editing {
        &[("Enter", "apply"), ("Esc", "clear")]
    } else {
        match app.tab {
            Tab::Overview => &[
                ("q", "quit"),
                ("Tab", "panels"),
                ("Space", "pause"),
                ("t", "theme"),
                ("?", "help"),
            ],
            Tab::Processes => &[
                ("↑↓", "select"),
                ("s", "sort"),
                ("r", "reverse"),
                ("/", "filter"),
                ("Space", "pause"),
                ("?", "help"),
            ],
            Tab::Disks => &[
                ("q", "quit"),
                ("Tab", "panels"),
                ("Space", "pause"),
                ("?", "help"),
            ],
        }
    };

    let mut spans = Vec::new();
    for (index, (key, description)) in hints.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            format!(" {key} "),
            Style::new()
                .bg(theme.accent)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {description}"),
            Style::new().fg(theme.muted),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn status_color(kind: StatusKind, theme: Theme) -> Color {
    match kind {
        StatusKind::Info => theme.accent,
        StatusKind::Success => theme.success,
        StatusKind::Warning => theme.warning,
        StatusKind::Error => theme.danger,
    }
}

fn status_icon(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Info => "i",
        StatusKind::Success => "✓",
        StatusKind::Warning => "!",
        StatusKind::Error => "×",
    }
}

fn render_overview(frame: &mut Frame, area: Rect, app: &App) {
    if area.width >= 100 && area.height >= 14 {
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)])
                .spacing(1)
                .areas(area);
        render_cpu(frame, left, app);

        if area.height >= 18 {
            let [memory, disks] = Layout::vertical([Constraint::Length(7), Constraint::Fill(1)])
                .spacing(1)
                .areas(right);
            render_memory(frame, memory, app);
            render_disks_overview(frame, disks, app);
        } else {
            render_memory(frame, right, app);
        }
        return;
    }

    if area.height >= 20 {
        let [cpu, memory, disks] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(5),
            Constraint::Length(5),
        ])
        .spacing(1)
        .areas(area);
        render_cpu(frame, cpu, app);
        render_memory(frame, memory, app);
        render_disks_overview(frame, disks, app);
    } else if area.height >= 12 {
        let [cpu, memory] = Layout::vertical([Constraint::Fill(1), Constraint::Length(6)])
            .spacing(1)
            .areas(area);
        render_cpu(frame, cpu, app);
        render_memory(frame, memory, app);
    } else {
        render_cpu(frame, area, app);
    }
}

fn render_cpu(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let cpu = &app.snapshot.cpu;
    let logical = cpu.cores.len();
    let core_description = match app.snapshot.physical_cores {
        Some(physical) if physical != logical => format!("{physical}C/{logical}T"),
        _ => format!("{logical} cores"),
    };
    let frequency = if cpu.frequency_mhz > 0 {
        format!(" · {:.1} GHz", cpu.frequency_mhz as f64 / 1000.0)
    } else {
        String::new()
    };
    let title = format!(
        " CPU {:.0}% · {}{} ",
        cpu.usage, core_description, frequency
    );
    let block = panel(theme, &title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }
    if logical == 0 {
        frame.render_widget(
            Paragraph::new("CPU metrics are unavailable.").style(Style::new().fg(theme.muted)),
            inner,
        );
        return;
    }

    let sparkline_height = u16::from(inner.height >= 3);
    let reserved = sparkline_height + u16::from(sparkline_height > 0);
    let cores_height = inner.height.saturating_sub(reserved);
    let rows_available = cores_height as usize;
    let max_columns = core_columns_by_width(inner.width);
    let columns = if rows_available == 0 {
        1
    } else {
        logical
            .div_ceil(rows_available)
            .clamp(1, max_columns)
            .min(logical)
    };
    let per_column = logical.div_ceil(columns);
    let rows = rows_available.min(per_column);

    if rows > 0 {
        let cores_area = Rect::new(inner.x, inner.y, inner.width, rows as u16);
        let column_areas = Layout::horizontal(std::iter::repeat_n(Constraint::Fill(1), columns))
            .spacing(1)
            .split(cores_area);
        let column_width = cores_area
            .width
            .saturating_sub(columns.saturating_sub(1) as u16)
            / columns as u16;
        let bar_width = if column_width >= 22 {
            (column_width as usize - 16).clamp(4, 10)
        } else {
            0
        };

        let mut column_lines: Vec<Vec<Line>> = (0..columns).map(|_| Vec::new()).collect();
        let mut shown = 0usize;
        for (column, lines) in column_lines.iter_mut().enumerate() {
            for row in 0..rows {
                let index = column * per_column + row;
                if index >= logical {
                    break;
                }
                lines.push(core_line(theme, index, cpu.cores[index], bar_width));
                shown += 1;
            }
        }

        if shown < logical
            && let Some(last) = column_lines.last_mut()
            && last.len() < rows
        {
            last.push(Line::from(Span::styled(
                format!("+{} more", logical - shown),
                Style::new().fg(theme.muted),
            )));
        }

        for (column_area, lines) in column_areas.iter().zip(column_lines) {
            frame.render_widget(Paragraph::new(lines), *column_area);
        }
    }

    if sparkline_height > 0 {
        let spark_area = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
        let width = inner.width as usize;
        let start = app.cpu_history.len().saturating_sub(width);
        let history = &app.cpu_history[start..];
        let data: &[u64] = if history.is_empty() { &[0] } else { history };
        let spark = Sparkline::default()
            .data(data)
            .max(100)
            .style(Style::new().fg(theme.accent));
        frame.render_widget(spark, spark_area);
    }
}

fn core_line(theme: Theme, index: usize, usage: f32, bar_width: usize) -> Line<'static> {
    let ratio = usage as f64 / 100.0;
    let color = theme.usage_color(ratio);
    let mut spans = vec![
        Span::styled(
            format!("core {:>2}", index + 1),
            Style::new().fg(theme.muted),
        ),
        Span::styled(format!(" {usage:>3.0}%"), Style::new().fg(color)),
    ];
    if bar_width > 0 {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            usage_bar(ratio, bar_width),
            Style::new().fg(color),
        ));
    }
    Line::from(spans)
}

fn core_columns_by_width(width: u16) -> usize {
    (width as usize / 18).clamp(1, 4)
}

fn render_memory(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let memory = &app.snapshot.memory;
    let block = panel(theme, "Memory");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let ram_ratio = memory.used_ratio();
    let swap_ratio = memory.swap_ratio();

    let ram = Gauge::default()
        .gauge_style(Style::new().fg(theme.usage_color(ram_ratio)))
        .label(Span::styled(
            format!(
                "RAM  {} / {} ({})",
                format_bytes(memory.used),
                format_bytes(memory.total),
                format_percent(ram_ratio)
            ),
            Style::new().fg(theme.text).bold(),
        ))
        .ratio(ram_ratio.clamp(0.0, 1.0))
        .use_unicode(true);
    frame.render_widget(ram, Rect::new(inner.x, inner.y, inner.width, 1));

    if inner.height >= 2 {
        let swap_y = if inner.height >= 3 {
            inner.y + 2
        } else {
            inner.y + 1
        };
        let swap_label = if memory.total_swap == 0 {
            "Swap  not configured".to_string()
        } else {
            format!(
                "Swap {} / {} ({})",
                format_bytes(memory.used_swap),
                format_bytes(memory.total_swap),
                format_percent(swap_ratio)
            )
        };
        let swap = Gauge::default()
            .gauge_style(Style::new().fg(theme.usage_color(swap_ratio)))
            .label(Span::styled(swap_label, Style::new().fg(theme.text).bold()))
            .ratio(swap_ratio.clamp(0.0, 1.0))
            .use_unicode(true);
        frame.render_widget(swap, Rect::new(inner.x, swap_y, inner.width, 1));
    }

    if inner.height >= 6 {
        let spark_area = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
        let width = inner.width as usize;
        let start = app.memory_history.len().saturating_sub(width);
        let history = &app.memory_history[start..];
        let data: &[u64] = if history.is_empty() { &[0] } else { history };
        let spark = Sparkline::default()
            .data(data)
            .max(100)
            .style(Style::new().fg(theme.usage_color(ram_ratio)));
        frame.render_widget(spark, spark_area);
    }
}

fn render_disks_overview(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let title = format!(" Disks · {} ", app.snapshot.disks.len());
    let block = panel(theme, &title);
    let inner = block.inner(area);

    if app.snapshot.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("No disks detected.")
                .style(Style::new().fg(theme.muted))
                .block(block),
            area,
        );
        return;
    }

    frame.render_widget(block, area);
    let bar_width = (inner.width as usize / 4).clamp(6, 12);
    let lines: Vec<Line> = app
        .snapshot
        .disks
        .iter()
        .take(inner.height as usize)
        .map(|disk| disk_overview_line(theme, disk, bar_width))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn disk_overview_line(theme: Theme, disk: &DiskInfo, bar_width: usize) -> Line<'static> {
    let ratio = disk.used_ratio();
    Line::from(vec![
        Span::styled(
            usage_bar(ratio, bar_width),
            Style::new().fg(theme.usage_color(ratio)),
        ),
        Span::styled(
            format!(" {:>3} ", format_percent(ratio)),
            Style::new().fg(theme.usage_color(ratio)).bold(),
        ),
        Span::styled(sanitize_text(&disk.mount, 40), Style::new().fg(theme.text)),
        Span::styled(
            format!(
                "  {}/{}",
                format_bytes_compact(disk.used()),
                format_bytes_compact(disk.total)
            ),
            Style::new().fg(theme.muted),
        ),
    ])
}

fn render_processes(frame: &mut Frame, area: Rect, app: &mut App) {
    let detail_height = u16::from(area.height >= 14) * 5;
    let (table_area, detail_area) = if detail_height > 0 {
        let [table, detail] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(detail_height)])
                .spacing(1)
                .areas(area);
        (table, Some(detail))
    } else {
        (area, None)
    };

    render_process_table(frame, table_area, app);

    if let Some(detail) = detail_area {
        render_process_details(frame, detail, app);
    }
}

fn render_process_table(frame: &mut Frame, area: Rect, app: &mut App) {
    let theme = app.theme;
    let total = app.snapshot.processes.len();
    let visible = app.process_indices.len();
    let filter = if app.filter.trim().is_empty() {
        String::new()
    } else {
        format!(" · filter \"{}\"", sanitize_text(app.filter.trim(), 24))
    };
    let count = if filter.is_empty() {
        format!("{total}")
    } else {
        format!("{visible}/{total}")
    };
    let title = format!(
        " Processes {count} · sort {}{filter} ",
        app.sort_description()
    );
    let block = panel(theme, &title);

    if app.process_indices.is_empty() {
        let message = if total == 0 {
            "No processes reported by the operating system."
        } else {
            "No processes match the current filter. Press x to clear it."
        };
        frame.render_widget(
            Paragraph::new(message)
                .alignment(Alignment::Center)
                .style(Style::new().fg(theme.muted))
                .block(block),
            area,
        );
        return;
    }

    let rows: Vec<Row> = app
        .process_indices
        .iter()
        .filter_map(|&index| app.snapshot.processes.get(index))
        .map(|process| process_row(process, &theme))
        .collect();

    let widths = process_columns(area.width);
    let table = Table::new(rows, widths)
        .header(Row::new(process_header(area.width)).style(Style::new().fg(theme.muted).bold()))
        .block(block)
        .column_spacing(1)
        .highlight_symbol("▌ ")
        .row_highlight_style(
            Style::new()
                .bg(theme.selection_bg)
                .fg(theme.selection_fg)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(table, area, &mut app.table_state);
}

fn process_header(width: u16) -> Vec<&'static str> {
    if width >= 72 {
        vec!["PID", "NAME", "CPU", "MEM", "STATE"]
    } else if width >= 52 {
        vec!["PID", "NAME", "CPU", "MEM"]
    } else {
        vec!["PID", "NAME", "CPU"]
    }
}

fn process_columns(width: u16) -> Vec<Constraint> {
    if width >= 72 {
        vec![
            Constraint::Length(7),
            Constraint::Fill(1),
            Constraint::Length(7),
            Constraint::Length(10),
            Constraint::Length(9),
        ]
    } else if width >= 52 {
        vec![
            Constraint::Length(6),
            Constraint::Fill(1),
            Constraint::Length(6),
            Constraint::Length(8),
        ]
    } else {
        vec![
            Constraint::Length(6),
            Constraint::Fill(1),
            Constraint::Length(6),
        ]
    }
}

fn process_row<'a>(process: &'a ProcessInfo, theme: &Theme) -> Row<'a> {
    let mut cells = vec![
        Cell::from(process.pid.to_string()),
        Cell::from(process.name.as_str()),
        Cell::from(format!("{:.1}%", process.cpu_usage)),
    ];
    cells.push(Cell::from(format_bytes_compact(process.memory)));
    cells.push(Cell::from(process.status.as_str()));

    Row::new(cells).style(Style::new().fg(theme.text))
}

fn render_process_details(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let block = panel(theme, "Selected process");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(process) = app.selected_process() else {
        frame.render_widget(
            Paragraph::new("Select a process with ↑/↓ or PageUp/PageDown.")
                .style(Style::new().fg(theme.muted)),
            inner,
        );
        return;
    };

    let exe = if process.exe.is_empty() {
        "—".to_string()
    } else {
        sanitize_text(&process.exe, 200)
    };
    let cmd = if process.cmd.is_empty() {
        "—".to_string()
    } else {
        sanitize_text(&process.cmd, 400)
    };

    let lines = vec![
        Line::from(vec![Span::styled(
            format!(
                "PID {} · {} · CPU {:.1}% · MEM {} · up {}",
                process.pid,
                process.status,
                process.cpu_usage,
                format_bytes(process.memory),
                format_duration(process.run_time),
            ),
            Style::new().fg(theme.text),
        )]),
        Line::from(vec![
            Span::styled("EXE  ", Style::new().fg(theme.accent).bold()),
            Span::styled(exe, Style::new().fg(theme.muted)),
        ]),
        Line::from(vec![
            Span::styled("CMD  ", Style::new().fg(theme.accent).bold()),
            Span::styled(cmd, Style::new().fg(theme.muted)),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_disks(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let title = format!(" Disks · {} ", app.snapshot.disks.len());
    let block = panel(theme, &title);

    if app.snapshot.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("No disks detected on this system.")
                .alignment(Alignment::Center)
                .style(Style::new().fg(theme.muted))
                .block(block),
            area,
        );
        return;
    }

    let show_file_system = area.width >= 60;
    let show_sizes = area.width >= 44;

    let rows: Vec<Row> = app
        .snapshot
        .disks
        .iter()
        .map(|disk| {
            let ratio = disk.used_ratio();
            let color = theme.usage_color(ratio);
            let mut cells = vec![Cell::from(sanitize_text(&disk.mount, 80))];
            if show_file_system {
                cells.push(Cell::from(if disk.file_system.is_empty() {
                    "—".to_string()
                } else {
                    sanitize_text(&disk.file_system, 20)
                }));
            }
            if show_sizes {
                cells.push(Cell::from(format_bytes(disk.used())));
                cells.push(Cell::from(format_bytes(disk.total)));
            }
            cells.push(Cell::from(Span::styled(
                format_percent(ratio),
                Style::new().fg(color).bold(),
            )));
            Row::new(cells)
        })
        .collect();

    let mut header = vec!["MOUNT"];
    if show_file_system {
        header.push("FS");
    }
    if show_sizes {
        header.push("USED");
        header.push("SIZE");
    }
    header.push("USE");

    let widths = if show_file_system {
        vec![
            Constraint::Fill(1),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(7),
        ]
    } else if show_sizes {
        vec![
            Constraint::Fill(1),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(7),
        ]
    } else {
        vec![Constraint::Fill(1), Constraint::Length(7)]
    };

    let table = Table::new(rows, widths)
        .header(Row::new(header).style(Style::new().fg(theme.muted).bold()))
        .block(block)
        .column_spacing(1);
    frame.render_widget(table, area);
}

fn render_help(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let width = area.width.saturating_sub(8).clamp(30, 76).min(area.width);
    let lines = help_lines(theme);
    let height = (lines.len() as u16 + 2)
        .min(area.height.saturating_sub(2).max(3))
        .min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect::new(x, y, width, height);

    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.accent))
        .padding(Padding::uniform(1))
        .title(Span::styled(" Help ", Style::new().fg(theme.accent).bold()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn help_lines(theme: Theme) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(Span::styled(
            "Ratatui Sys Monitor",
            Style::new().fg(theme.accent).bold(),
        )),
        Line::from(Span::styled(
            "A read-only system monitor. No data leaves this machine.",
            Style::new().fg(theme.muted),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Navigation",
            Style::new().fg(theme.accent).bold(),
        )),
        help_line(theme, "Tab / Shift+Tab", "Switch panels"),
        help_line(theme, "1 / 2 / 3", "Overview / Processes / Disks"),
        help_line(theme, "↑ ↓ / PageUp/Down", "Move process selection"),
        help_line(theme, "Home / End", "First / last process"),
        Line::from(""),
        Line::from(Span::styled(
            "Monitoring",
            Style::new().fg(theme.accent).bold(),
        )),
        help_line(theme, "Space", "Pause / resume metrics"),
        help_line(theme, "s / r", "Cycle sort field / reverse order"),
        help_line(theme, "/", "Filter processes by name or PID"),
        help_line(theme, "x", "Clear the process filter"),
        help_line(theme, "t", "Cycle color theme"),
        Line::from(""),
        Line::from(Span::styled(
            "Application",
            Style::new().fg(theme.accent).bold(),
        )),
        help_line(theme, "?", "Toggle this help"),
        help_line(theme, "q / Esc / Ctrl+C", "Quit"),
        Line::from(""),
        Line::from(Span::styled(
            "Press ? or Esc to close.",
            Style::new().fg(theme.muted),
        )),
    ];
    lines.shrink_to_fit();
    lines
}

fn help_line(theme: Theme, key: &str, description: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("  {key:<18}"), Style::new().fg(theme.accent)),
        Span::styled(description.to_string(), Style::new().fg(theme.text)),
    ])
}

fn panel(theme: Theme, title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .padding(Padding::horizontal(1))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(theme.accent).bold(),
        ))
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::*;
    use crate::app::App;
    use crate::config::Config;
    use crate::metrics::{CpuStats, DiskInfo, MemoryStats, ProcessInfo, Snapshot};

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            hostname: "workstation".to_string(),
            os_name: "Test OS 1.0".to_string(),
            kernel_version: "6.1.0".to_string(),
            physical_cores: Some(4),
            uptime_secs: 93_784,
            load_average: Some(crate::metrics::LoadAverage {
                one: 1.2,
                five: 1.0,
                fifteen: 0.8,
            }),
            cpu: CpuStats {
                usage: 42.0,
                cores: vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0],
                brand: "Test CPU".to_string(),
                frequency_mhz: 3_600,
            },
            memory: MemoryStats {
                total: 16 * 1024 * 1024 * 1024,
                used: 8 * 1024 * 1024 * 1024,
                total_swap: 4 * 1024 * 1024 * 1024,
                used_swap: 1024 * 1024 * 1024,
            },
            disks: vec![
                DiskInfo {
                    name: "disk0".to_string(),
                    mount: "/".to_string(),
                    file_system: "ext4".to_string(),
                    total: 512 * 1024 * 1024 * 1024,
                    available: 256 * 1024 * 1024 * 1024,
                    removable: false,
                },
                DiskInfo {
                    name: "disk1".to_string(),
                    mount: "/data".to_string(),
                    file_system: "xfs".to_string(),
                    total: 1024 * 1024 * 1024 * 1024,
                    available: 100 * 1024 * 1024 * 1024,
                    removable: true,
                },
            ],
            processes: vec![
                ProcessInfo {
                    pid: 10,
                    name: "alpha".to_string(),
                    cpu_usage: 5.0,
                    memory: 100 * 1024 * 1024,
                    status: "Sleep".to_string(),
                    run_time: 100,
                    exe: "/usr/bin/alpha".to_string(),
                    cmd: "alpha --serve".to_string(),
                },
                ProcessInfo {
                    pid: 20,
                    name: "rustc".to_string(),
                    cpu_usage: 55.0,
                    memory: 300 * 1024 * 1024,
                    status: "Run".to_string(),
                    run_time: 200,
                    exe: "/usr/bin/rustc".to_string(),
                    cmd: "rustc main.rs".to_string(),
                },
            ],
            warnings: Vec::new(),
        }
    }

    fn app() -> App {
        App::new(sample_snapshot(), Config::default())
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn render_text(width: u16, height: u16, app: &mut App) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render(frame, app))
            .expect("render should succeed");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn renders_overview_at_common_sizes() {
        let mut app = app();
        let text = render_text(120, 40, &mut app);
        assert!(text.contains("Ratatui Sys Monitor"));
        assert!(text.contains("CPU"));
        assert!(text.contains("Memory"));
        assert!(text.contains("Disks"));

        let text = render_text(80, 24, &mut app);
        assert!(text.contains("Ratatui Sys Monitor"));
        assert!(text.contains("Memory"));
    }

    #[test]
    fn renders_processes_filter_and_details() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('2')));
        let text = render_text(100, 30, &mut app);
        assert!(text.contains("rustc"));
        assert!(text.contains("Selected process"));
        assert!(text.contains("PID 20"));

        app.handle_key(key(KeyCode::Char('/')));
        for ch in "alpha".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        let text = render_text(100, 30, &mut app);
        assert!(text.contains("alpha"));
        assert!(!text.contains("rustc"));
    }

    #[test]
    fn renders_disks_and_help() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('3')));
        let text = render_text(100, 30, &mut app);
        assert!(text.contains("ext4"));
        assert!(text.contains("USE"));

        app.handle_key(key(KeyCode::Char('?')));
        let text = render_text(100, 30, &mut app);
        assert!(text.contains("Help"));
        assert!(text.contains("Navigation"));
    }

    #[test]
    fn renders_empty_states() {
        let mut app = App::new(Snapshot::default(), Config::default());
        app.handle_key(key(KeyCode::Char('2')));
        let text = render_text(80, 24, &mut app);
        assert!(text.contains("No processes reported"));

        app.handle_key(key(KeyCode::Char('3')));
        let text = render_text(80, 24, &mut app);
        assert!(text.contains("No disks detected"));
    }

    #[test]
    fn renders_small_terminal_message() {
        let mut app = app();
        let text = render_text(20, 6, &mut app);
        assert!(text.contains("Terminal too small"));
    }

    #[test]
    fn core_columns_adapt_to_width() {
        assert_eq!(core_columns_by_width(10), 1);
        assert_eq!(core_columns_by_width(40), 2);
        assert_eq!(core_columns_by_width(80), 4);
        assert_eq!(core_columns_by_width(200), 4);
    }

    #[test]
    fn process_and_disk_columns_adapt() {
        assert_eq!(process_header(80).len(), 5);
        assert_eq!(process_header(60).len(), 4);
        assert_eq!(process_header(40).len(), 3);
        assert_eq!(process_columns(80).len(), 5);
        assert_eq!(process_columns(40).len(), 3);
    }
}
