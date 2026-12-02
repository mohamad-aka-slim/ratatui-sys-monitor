use std::process::ExitCode;

use ratatui_sys_monitor::config::{Startup, help_text, parse_args, version_text};

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(Startup::Run(config)) => match ratatui_sys_monitor::run(config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("ratatui-sys-monitor: {error}");
                ExitCode::FAILURE
            }
        },
        Ok(Startup::Help) => {
            println!("{}", help_text());
            ExitCode::SUCCESS
        }
        Ok(Startup::Version) => {
            println!("{}", version_text());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ratatui-sys-monitor: {error}");
            eprintln!();
            eprintln!("Run `ratatui-sys-monitor --help` for usage.");
            ExitCode::FAILURE
        }
    }
}
