//! Pure formatting and terminal-safety helpers.
//!
//! Everything that originates outside the process (host names, process names,
//! command lines, mount points) is untrusted input for a terminal application:
//! control characters could be used to inject escape sequences. All display
//! helpers therefore sanitize before rendering.

use std::fmt::Write as _;

const BIDI_CONTROLS: &[char] = &[
    '\u{061c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Returns `true` for characters that are safe to place in a terminal cell.
///
/// This rejects C0/C1 control characters and Unicode bidirectional controls,
/// which are the usual building blocks for terminal escape/spoofing attacks.
pub fn is_render_safe(ch: char) -> bool {
    !ch.is_control() && !BIDI_CONTROLS.contains(&ch)
}

/// Sanitizes untrusted text for terminal display.
///
/// Control characters are replaced with spaces and the result is truncated to
/// `max_chars` characters (an ellipsis is appended when truncation happens).
pub fn sanitize_text(input: &str, max_chars: usize) -> String {
    let mut output = String::with_capacity(input.len().min(max_chars.saturating_mul(4)));

    for (seen, ch) in input.chars().enumerate() {
        if seen >= max_chars {
            output.push('…');
            break;
        }
        output.push(if is_render_safe(ch) { ch } else { ' ' });
    }

    output.trim_end().to_string()
}

/// Formats a byte count using binary units, for example `15.8 GiB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }

    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    format!("{value:.1} {}", UNITS[unit])
}

/// Formats a byte count compactly, for example `15.8G` or `428M`.
pub fn format_bytes_compact(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    if bytes < 1024 {
        return format!("{bytes}B");
    }

    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    let mut result = String::new();
    let _ = write!(result, "{value:.1}{}", UNITS[unit]);
    result
}

/// Formats an uptime/duration in seconds as a compact human-readable string.
pub fn format_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = seconds % 86_400 / 3_600;
    let minutes = seconds % 3_600 / 60;

    if days > 0 {
        format!("{days}d {hours:02}h {minutes:02}m")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {:02}s", seconds % 60)
    } else {
        format!("{}s", seconds % 60)
    }
}

/// Formats a ratio (`0.0..=1.0`) as a whole percentage.
pub fn format_percent(ratio: f64) -> String {
    format!("{:.0}%", ratio.clamp(0.0, 1.0) * 100.0)
}

/// Builds a small textual usage bar that is safe on any terminal.
pub fn usage_bar(ratio: f64, width: usize) -> String {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as usize;
    let mut bar = String::with_capacity(width);
    bar.extend(std::iter::repeat_n('█', filled.min(width)));
    bar.extend(std::iter::repeat_n('░', width.saturating_sub(filled)));
    bar
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_escape_sequences_and_newlines() {
        let input = "evil\u{1b}[31mred\nnext\rline";
        let output = sanitize_text(input, 100);
        assert!(!output.contains('\u{1b}'));
        assert!(!output.contains('\n'));
        assert!(!output.contains('\r'));
        assert!(output.contains("evil"));
    }

    #[test]
    fn sanitizes_bidi_controls() {
        let output = sanitize_text("safe\u{202e}txt", 100);
        assert!(!output.contains('\u{202e}'));
    }

    #[test]
    fn truncates_with_ellipsis() {
        assert_eq!(sanitize_text("abcdef", 3), "abc…");
        assert_eq!(sanitize_text("abc", 3), "abc");
    }

    #[test]
    fn formats_binary_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(15 * 1024 * 1024 * 1024), "15.0 GiB");
        assert_eq!(format_bytes_compact(1536), "1.5K");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0), "0s");
        assert_eq!(format_duration(65), "1m 05s");
        assert_eq!(format_duration(3_600), "1h 00m");
        assert_eq!(format_duration(90_061), "1d 01h 01m");
    }

    #[test]
    fn builds_usage_bar() {
        assert_eq!(usage_bar(0.0, 4), "░░░░");
        assert_eq!(usage_bar(1.0, 4), "████");
        assert_eq!(usage_bar(0.5, 4), "██░░");
    }
}
