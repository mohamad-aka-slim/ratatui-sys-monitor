//! Command-line configuration. There is intentionally no config file and no
//! environment-dependent behavior: this is a local, read-only monitor.

use std::time::Duration;

use crate::theme::ThemeName;

pub const MIN_TICK_MS: u64 = 100;
pub const MAX_TICK_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub tick_rate: Duration,
    pub process_interval: Duration,
    pub disk_interval: Duration,
    pub theme: ThemeName,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tick_rate: Duration::from_millis(250),
            process_interval: Duration::from_millis(1_000),
            disk_interval: Duration::from_millis(5_000),
            theme: ThemeName::Default,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Startup {
    Run(Config),
    Help,
    Version,
}

/// Parses CLI arguments without allocating a dependency for argument parsing.
pub fn parse_args<I, S>(args: I) -> Result<Startup, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut config = Config::default();
    let mut args = args.into_iter().map(Into::into);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Startup::Help),
            "-V" | "--version" => return Ok(Startup::Version),
            "--tick-ms" => {
                let value = next_value(&mut args, "--tick-ms")?;
                config.tick_rate = parse_ms(&value, "--tick-ms")?;
            }
            "--process-interval-ms" => {
                let value = next_value(&mut args, "--process-interval-ms")?;
                config.process_interval = parse_ms(&value, "--process-interval-ms")?;
            }
            "--disk-interval-ms" => {
                let value = next_value(&mut args, "--disk-interval-ms")?;
                config.disk_interval = parse_ms(&value, "--disk-interval-ms")?;
            }
            "--theme" => {
                let value = next_value(&mut args, "--theme")?;
                config.theme = ThemeName::parse(&value).ok_or_else(|| {
                    format!(
                        "invalid value `{value}` for --theme (expected default, high-contrast, or mono)"
                    )
                })?;
            }
            other => {
                if let Some(value) = other.strip_prefix("--tick-ms=") {
                    config.tick_rate = parse_ms(value, "--tick-ms")?;
                } else if let Some(value) = other.strip_prefix("--process-interval-ms=") {
                    config.process_interval = parse_ms(value, "--process-interval-ms")?;
                } else if let Some(value) = other.strip_prefix("--disk-interval-ms=") {
                    config.disk_interval = parse_ms(value, "--disk-interval-ms")?;
                } else if let Some(value) = other.strip_prefix("--theme=") {
                    config.theme = ThemeName::parse(value).ok_or_else(|| {
                        format!(
                            "invalid value `{value}` for --theme (expected default, high-contrast, or mono)"
                        )
                    })?;
                } else {
                    return Err(format!("unrecognized argument `{other}`"));
                }
            }
        }
    }

    Ok(Startup::Run(config))
}

fn next_value<I>(args: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    args.next()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_ms(value: &str, flag: &str) -> Result<Duration, String> {
    let millis: u64 = value
        .parse()
        .map_err(|_| format!("invalid value `{value}` for {flag} (expected milliseconds)"))?;
    if !(MIN_TICK_MS..=MAX_TICK_MS).contains(&millis) {
        return Err(format!(
            "{flag} must be between {MIN_TICK_MS} and {MAX_TICK_MS} ms"
        ));
    }
    Ok(Duration::from_millis(millis))
}

pub fn help_text() -> String {
    format!(
        "ratatui-sys-monitor {version}

A fast, read-only terminal system monitor.

USAGE:
    ratatui-sys-monitor [OPTIONS]

OPTIONS:
    -h, --help                     Print this help and exit
    -V, --version                  Print the version and exit
        --tick-ms <MS>            UI/metrics refresh interval (default: 250)
        --process-interval-ms <MS> Process refresh interval (default: 1000)
        --disk-interval-ms <MS>   Disk refresh interval (default: 5000)
        --theme <NAME>            default, high-contrast, or mono

KEYS:
    Tab / Shift+Tab   Switch panels (or use 1, 2, 3)
    Space             Pause / resume metrics
    s / r             Cycle process sort / reverse sort
    / / x             Filter processes / clear filter
    t                 Cycle color theme
    ?                 Toggle help
    q / Esc / Ctrl+C  Quit

NETWORK / DATA:
    This program makes no network requests and writes no files. All metrics are
    read from the local operating system and stay on this machine.",
        version = env!("CARGO_PKG_VERSION")
    )
}

pub fn version_text() -> String {
    format!("ratatui-sys-monitor {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let Startup::Run(config) = parse_args(Vec::<String>::new()).unwrap() else {
            panic!("expected run");
        };
        assert_eq!(config, Config::default());
    }

    #[test]
    fn parses_flags_and_equals_form() {
        let Startup::Run(config) = parse_args([
            "--tick-ms",
            "500",
            "--process-interval-ms=2000",
            "--disk-interval-ms",
            "10000",
            "--theme",
            "mono",
        ])
        .unwrap() else {
            panic!("expected run");
        };
        assert_eq!(config.tick_rate, Duration::from_millis(500));
        assert_eq!(config.process_interval, Duration::from_millis(2_000));
        assert_eq!(config.disk_interval, Duration::from_millis(10_000));
        assert_eq!(config.theme, ThemeName::Mono);
    }

    #[test]
    fn rejects_unknown_or_invalid_values() {
        assert!(parse_args(["--nope"]).is_err());
        assert!(parse_args(["--tick-ms", "10"]).is_err());
        assert!(parse_args(["--tick-ms", "abc"]).is_err());
        assert!(parse_args(["--theme", "rainbow"]).is_err());
        assert!(parse_args(["--tick-ms"]).is_err());
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse_args(["--help"]).unwrap(), Startup::Help);
        assert_eq!(parse_args(["-V"]).unwrap(), Startup::Version);
        assert!(help_text().contains("--tick-ms"));
        assert!(version_text().contains(env!("CARGO_PKG_VERSION")));
    }
}
