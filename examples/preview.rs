use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_sys_monitor::app::App;
use ratatui_sys_monitor::config::Config;
use ratatui_sys_monitor::metrics::Collector;
use ratatui_sys_monitor::ui;

fn dump(width: u16, height: u16, app: &mut App) {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| ui::render(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..height {
        let mut line = String::new();
        for x in 0..width {
            line.push_str(buffer[(x, y)].symbol());
        }
        println!("{line}");
    }
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn main() {
    let collector = Collector::new(&Config::default()).unwrap();
    let mut app = App::new(collector.snapshot().clone(), Config::default());
    println!("=== overview 100x30 ===");
    dump(100, 30, &mut app);
    println!("=== overview 80x24 ===");
    dump(80, 24, &mut app);
    press(&mut app, KeyCode::Char('2'));
    println!("=== processes 100x30 ===");
    dump(100, 30, &mut app);
    press(&mut app, KeyCode::Char('3'));
    println!("=== disks 80x24 ===");
    dump(80, 24, &mut app);
    press(&mut app, KeyCode::Char('?'));
    println!("=== help 100x30 ===");
    dump(100, 30, &mut app);
}
