//! UI-independent application state and key handling.

use std::cmp::Ordering;
use std::time::Duration;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::TableState;

use crate::config::Config;
use crate::format::is_render_safe;
use crate::metrics::{ProcessInfo, Snapshot};
use crate::theme::{Theme, ThemeName};

/// Maximum number of samples kept for the CPU/memory sparklines.
pub const HISTORY_LEN: usize = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Processes,
    Disks,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Overview, Self::Processes, Self::Disks];

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::Disks => "Disks",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Overview => Self::Processes,
            Self::Processes => Self::Disks,
            Self::Disks => Self::Overview,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            Self::Overview => Self::Disks,
            Self::Processes => Self::Overview,
            Self::Disks => Self::Processes,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Overview => 0,
            Self::Processes => 1,
            Self::Disks => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessSort {
    #[default]
    Cpu,
    Memory,
    Name,
    Pid,
}

impl ProcessSort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "memory",
            Self::Name => "name",
            Self::Pid => "PID",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Memory,
            Self::Memory => Self::Name,
            Self::Name => Self::Pid,
            Self::Pid => Self::Cpu,
        }
    }

    pub fn default_descending(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub text: String,
    pub kind: StatusKind,
}

impl StatusMessage {
    pub fn new(text: impl Into<String>, kind: StatusKind) -> Self {
        Self {
            text: text.into(),
            kind,
        }
    }
}

pub struct App {
    pub config: Config,
    pub theme: Theme,
    pub tab: Tab,
    pub snapshot: Snapshot,
    pub cpu_history: Vec<u64>,
    pub memory_history: Vec<u64>,
    pub process_indices: Vec<usize>,
    pub process_sort: ProcessSort,
    pub sort_descending: bool,
    pub filter: String,
    pub filter_editing: bool,
    pub status: Option<StatusMessage>,
    pub show_help: bool,
    pub paused: bool,
    pub running: bool,
    pub table_state: TableState,
}

impl App {
    pub fn new(snapshot: Snapshot, config: Config) -> Self {
        let theme = Theme::new(config.theme);
        let mut app = Self {
            config,
            theme,
            tab: Tab::Overview,
            snapshot,
            cpu_history: Vec::with_capacity(HISTORY_LEN),
            memory_history: Vec::with_capacity(HISTORY_LEN),
            process_indices: Vec::new(),
            process_sort: ProcessSort::Cpu,
            sort_descending: ProcessSort::Cpu.default_descending(),
            filter: String::new(),
            filter_editing: false,
            status: None,
            show_help: false,
            paused: false,
            running: true,
            table_state: TableState::default(),
        };
        app.push_history();
        app.rebuild_process_view();
        app
    }

    pub fn tick_rate(&self) -> Duration {
        self.config.tick_rate
    }

    pub fn update_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.push_history();
        self.rebuild_process_view();
    }

    fn push_history(&mut self) {
        let cpu = self.snapshot.cpu.usage.clamp(0.0, 100.0).round() as u64;
        let memory = (self.snapshot.memory.used_ratio() * 100.0)
            .clamp(0.0, 100.0)
            .round() as u64;
        push_capped(&mut self.cpu_history, cpu, HISTORY_LEN);
        push_capped(&mut self.memory_history, memory, HISTORY_LEN);
    }

    pub fn set_status(&mut self, text: impl Into<String>, kind: StatusKind) {
        self.status = Some(StatusMessage::new(text, kind));
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            self.running = false;
            return;
        }

        if self.filter_editing {
            self.handle_filter_key(key);
            return;
        }

        if self.show_help {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') => self.show_help = false,
                KeyCode::Char('q' | 'Q') => self.running = false,
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q' | 'Q') | KeyCode::Esc => self.running = false,
            KeyCode::Tab => self.set_tab(self.tab.next()),
            KeyCode::BackTab => self.set_tab(self.tab.previous()),
            KeyCode::Char('1') => self.set_tab(Tab::Overview),
            KeyCode::Char('2') => self.set_tab(Tab::Processes),
            KeyCode::Char('3') => self.set_tab(Tab::Disks),
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char(' ') => self.toggle_pause(),
            KeyCode::Char('t' | 'T') => self.cycle_theme(),
            KeyCode::Char('s' | 'S') => self.cycle_sort(),
            KeyCode::Char('r' | 'R') => self.reverse_sort(),
            KeyCode::Char('/') => {
                self.set_tab(Tab::Processes);
                self.filter_editing = true;
            }
            KeyCode::Char('x' | 'X') => self.clear_filter(),
            KeyCode::Down => self.move_selection(1),
            KeyCode::Up => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::Home => self.select_first(),
            KeyCode::End => self.select_last(),
            _ => {}
        }
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                let had_filter = !self.filter.is_empty();
                self.filter.clear();
                self.filter_editing = false;
                self.rebuild_process_view();
                if had_filter {
                    self.set_status("Filter cleared", StatusKind::Info);
                }
            }
            KeyCode::Enter => {
                self.filter_editing = false;
                if self.filter.trim().is_empty() {
                    self.set_status("No process filter active", StatusKind::Info);
                } else {
                    self.set_status(
                        format!("Filter: {}", self.filter.trim()),
                        StatusKind::Success,
                    );
                }
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.rebuild_process_view();
            }
            KeyCode::Char(ch) if is_render_safe(ch) && self.filter.chars().count() < 64 => {
                self.filter.push(ch);
                self.rebuild_process_view();
            }
            _ => {}
        }
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab == Tab::Processes {
            self.clamp_selection();
        }
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            self.set_status("Paused · press Space to resume", StatusKind::Warning);
        } else {
            self.set_status("Monitoring resumed", StatusKind::Success);
        }
    }

    fn cycle_theme(&mut self) {
        let name = self.theme.name.next();
        self.theme = Theme::new(name);
        self.config.theme = name;
        self.set_status(format!("Theme: {}", name.label()), StatusKind::Info);
    }

    fn cycle_sort(&mut self) {
        self.process_sort = self.process_sort.next();
        self.sort_descending = self.process_sort.default_descending();
        self.set_tab(Tab::Processes);
        self.rebuild_process_view();
        self.set_status(
            format!(
                "Sorted by {} · press r to reverse",
                self.process_sort.label()
            ),
            StatusKind::Info,
        );
    }

    fn reverse_sort(&mut self) {
        self.sort_descending = !self.sort_descending;
        self.rebuild_process_view();
        self.set_status(
            format!(
                "Sorted by {} ({})",
                self.process_sort.label(),
                if self.sort_descending {
                    "descending"
                } else {
                    "ascending"
                }
            ),
            StatusKind::Info,
        );
    }

    fn clear_filter(&mut self) {
        if self.filter.is_empty() {
            self.set_status("No process filter is active", StatusKind::Info);
            return;
        }
        self.filter.clear();
        self.rebuild_process_view();
        self.set_status("Filter cleared", StatusKind::Info);
    }

    pub fn rebuild_process_view(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .snapshot
            .processes
            .iter()
            .enumerate()
            .filter(|(_, process)| {
                needle.is_empty()
                    || process.name.to_lowercase().contains(&needle)
                    || process.pid.to_string().contains(&needle)
            })
            .map(|(index, _)| index)
            .collect();

        indices.sort_by(|&left, &right| {
            compare_process(
                &self.snapshot.processes[left],
                &self.snapshot.processes[right],
                self.process_sort,
            )
        });
        if self.sort_descending {
            indices.reverse();
        }

        self.process_indices = indices;
        self.clamp_selection();
    }

    fn clamp_selection(&mut self) {
        if self.process_indices.is_empty() {
            *self.table_state.selected_mut() = None;
            *self.table_state.offset_mut() = 0;
            return;
        }

        let last = self.process_indices.len() - 1;
        let selected = self.table_state.selected().unwrap_or(0).min(last);
        *self.table_state.selected_mut() = Some(selected);
    }

    fn move_selection(&mut self, delta: isize) {
        if self.tab != Tab::Processes || self.process_indices.is_empty() {
            return;
        }
        let last = self.process_indices.len() as isize - 1;
        let current = self.table_state.selected().unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, last) as usize;
        *self.table_state.selected_mut() = Some(next);
    }

    fn select_first(&mut self) {
        if self.tab == Tab::Processes && !self.process_indices.is_empty() {
            *self.table_state.selected_mut() = Some(0);
        }
    }

    fn select_last(&mut self) {
        if self.tab == Tab::Processes && !self.process_indices.is_empty() {
            *self.table_state.selected_mut() = Some(self.process_indices.len() - 1);
        }
    }

    pub fn selected_process(&self) -> Option<&ProcessInfo> {
        self.table_state
            .selected()
            .and_then(|index| self.process_indices.get(index))
            .and_then(|&index| self.snapshot.processes.get(index))
    }

    pub fn visible_process_count(&self) -> usize {
        self.process_indices.len()
    }

    pub fn sort_description(&self) -> String {
        format!(
            "{} {}",
            self.process_sort.label(),
            if self.sort_descending { "↓" } else { "↑" }
        )
    }

    pub fn theme_name(&self) -> ThemeName {
        self.theme.name
    }
}

fn compare_process(left: &ProcessInfo, right: &ProcessInfo, sort: ProcessSort) -> Ordering {
    let order = match sort {
        ProcessSort::Cpu => left.cpu_usage.total_cmp(&right.cpu_usage),
        ProcessSort::Memory => left.memory.cmp(&right.memory),
        ProcessSort::Name => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
        ProcessSort::Pid => left.pid.cmp(&right.pid),
    };
    order.then_with(|| left.pid.cmp(&right.pid))
}

fn push_capped(history: &mut Vec<u64>, value: u64, capacity: usize) {
    if capacity == 0 {
        return;
    }
    if history.len() == capacity {
        history.remove(0);
    }
    history.push(value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{CpuStats, MemoryStats};

    fn process(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_string(),
            cpu_usage: cpu,
            memory,
            status: "Sleep".to_string(),
            run_time: 60,
            exe: format!("/usr/bin/{name}"),
            cmd: format!("{name} --run"),
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            hostname: "test-host".to_string(),
            os_name: "Test OS".to_string(),
            kernel_version: "1.0".to_string(),
            physical_cores: Some(2),
            uptime_secs: 3_661,
            cpu: CpuStats {
                usage: 42.0,
                cores: vec![10.0, 20.0, 30.0, 40.0],
                brand: "Test CPU".to_string(),
                frequency_mhz: 3_200,
            },
            memory: MemoryStats {
                total: 16 * 1024 * 1024 * 1024,
                used: 8 * 1024 * 1024 * 1024,
                total_swap: 4 * 1024 * 1024 * 1024,
                used_swap: 1024 * 1024 * 1024,
            },
            processes: vec![
                process(10, "alpha", 5.0, 100),
                process(20, "rustc", 50.0, 300),
                process(30, "beta", 20.0, 200),
            ],
            ..Snapshot::default()
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn app() -> App {
        App::new(snapshot(), Config::default())
    }

    #[test]
    fn starts_on_overview_with_initial_history() {
        let app = app();
        assert_eq!(app.tab, Tab::Overview);
        assert!(app.running);
        assert_eq!(app.cpu_history, vec![42]);
        assert_eq!(app.process_indices.len(), 3);
    }

    #[test]
    fn tabs_quit_and_help_work() {
        let mut app = app();
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.tab, Tab::Processes);
        app.handle_key(key(KeyCode::Char('3')));
        assert_eq!(app.tab, Tab::Disks);
        app.handle_key(key(KeyCode::Char('?')));
        assert!(app.show_help);
        app.handle_key(key(KeyCode::Esc));
        assert!(!app.show_help);
        assert!(app.running);
        app.handle_key(key(KeyCode::Char('q')));
        assert!(!app.running);
    }

    #[test]
    fn pause_and_theme_toggle() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char(' ')));
        assert!(app.paused);
        app.handle_key(key(KeyCode::Char(' ')));
        assert!(!app.paused);

        let original = app.theme.name;
        app.handle_key(key(KeyCode::Char('t')));
        assert_ne!(app.theme.name, original);
        assert_eq!(app.config.theme, app.theme.name);
    }

    #[test]
    fn filters_live_and_escape_clears() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('/')));
        assert!(app.filter_editing);
        assert_eq!(app.tab, Tab::Processes);

        for ch in "rust".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        assert_eq!(app.filter, "rust");
        assert_eq!(app.process_indices.len(), 1);
        assert_eq!(app.selected_process().unwrap().name, "rustc");

        app.handle_key(key(KeyCode::Esc));
        assert!(!app.filter_editing);
        assert!(app.filter.is_empty());
        assert_eq!(app.process_indices.len(), 3);
    }

    #[test]
    fn filters_by_pid() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('/')));
        for ch in "20".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        assert_eq!(app.process_indices.len(), 1);
        assert_eq!(app.selected_process().unwrap().pid, 20);
    }

    #[test]
    fn q_is_text_while_filtering() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('/')));
        app.handle_key(key(KeyCode::Char('q')));
        assert!(app.running);
        assert_eq!(app.filter, "q");
        assert_eq!(app.process_indices.len(), 0);
    }

    fn visible_names(app: &App) -> Vec<&str> {
        app.process_indices
            .iter()
            .map(|&index| app.snapshot.processes[index].name.as_str())
            .collect()
    }

    #[test]
    fn sorts_by_cpu_memory_and_reverses() {
        let mut app = app();

        assert_eq!(visible_names(&app), vec!["rustc", "beta", "alpha"]);
        app.handle_key(key(KeyCode::Char('r')));
        assert_eq!(visible_names(&app), vec!["alpha", "beta", "rustc"]);
        app.handle_key(key(KeyCode::Char('s')));
        assert_eq!(app.process_sort, ProcessSort::Memory);
        assert_eq!(visible_names(&app), vec!["rustc", "beta", "alpha"]);
        app.handle_key(key(KeyCode::Char('s')));
        assert_eq!(app.process_sort, ProcessSort::Name);
        assert_eq!(visible_names(&app), vec!["alpha", "beta", "rustc"]);
    }

    #[test]
    fn selection_is_clamped_after_filtering() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('2')));
        app.handle_key(key(KeyCode::End));
        assert_eq!(app.table_state.selected(), Some(2));
        app.handle_key(key(KeyCode::PageDown));
        assert_eq!(app.table_state.selected(), Some(2));

        app.handle_key(key(KeyCode::Char('/')));
        for ch in "rust".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.table_state.selected(), Some(0));
        assert_eq!(app.visible_process_count(), 1);

        app.handle_key(key(KeyCode::Char('x')));
        assert_eq!(app.visible_process_count(), 3);
    }

    #[test]
    fn update_snapshot_refreshes_history() {
        let mut app = app();
        let mut next = snapshot();
        next.cpu.usage = 88.0;
        next.memory.used = 12 * 1024 * 1024 * 1024;
        app.update_snapshot(next);

        assert_eq!(app.cpu_history, vec![42, 88]);
        assert_eq!(app.memory_history.last(), Some(&75));
    }

    #[test]
    fn history_is_capped() {
        let mut history = Vec::new();
        for value in 0..(HISTORY_LEN as u64 + 10) {
            push_capped(&mut history, value, HISTORY_LEN);
        }
        assert_eq!(history.len(), HISTORY_LEN);
        assert_eq!(history.first(), Some(&10));
        assert_eq!(history.last(), Some(&(HISTORY_LEN as u64 + 9)));
    }
}
