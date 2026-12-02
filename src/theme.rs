//! Semantic color themes.
//!
//! The UI never hard-codes colors; it uses this palette so contrast and
//! color-blind/limited-terminal modes stay consistent.

use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeName {
    #[default]
    Default,
    HighContrast,
    Mono,
}

impl ThemeName {
    pub const ALL: [Self; 3] = [Self::Default, Self::HighContrast, Self::Mono];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::HighContrast => "high contrast",
            Self::Mono => "monochrome",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::HighContrast,
            Self::HighContrast => Self::Mono,
            Self::Mono => Self::Default,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "default" | "dark" => Some(Self::Default),
            "high-contrast" | "highcontrast" | "hc" | "contrast" => Some(Self::HighContrast),
            "mono" | "monochrome" | "no-color" | "nocolor" => Some(Self::Mono),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: ThemeName,
    pub accent: Color,
    pub text: Color,
    pub muted: Color,
    pub border: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}

impl Theme {
    pub fn new(name: ThemeName) -> Self {
        match name {
            ThemeName::Default => Self {
                name,
                accent: Color::LightBlue,
                text: Color::White,
                muted: Color::DarkGray,
                border: Color::DarkGray,
                success: Color::Green,
                warning: Color::Yellow,
                danger: Color::Red,
                selection_bg: Color::Indexed(24),
                selection_fg: Color::White,
            },
            ThemeName::HighContrast => Self {
                name,
                accent: Color::Cyan,
                text: Color::White,
                muted: Color::Gray,
                border: Color::Gray,
                success: Color::LightGreen,
                warning: Color::LightYellow,
                danger: Color::LightRed,
                selection_bg: Color::Blue,
                selection_fg: Color::White,
            },
            ThemeName::Mono => Self {
                name,
                accent: Color::White,
                text: Color::DarkGray,
                muted: Color::Gray,
                border: Color::DarkGray,
                success: Color::White,
                warning: Color::White,
                danger: Color::White,
                selection_bg: Color::Gray,
                selection_fg: Color::Black,
            },
        }
    }

    /// Color for a `0.0..=1.0` utilization ratio.
    pub fn usage_color(self, ratio: f64) -> Color {
        if self.name == ThemeName::Mono {
            return self.accent;
        }
        if ratio < 0.70 {
            self.success
        } else if ratio < 0.90 {
            self.warning
        } else {
            self.danger
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(ThemeName::Default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_cycle() {
        assert_eq!(ThemeName::Default.next(), ThemeName::HighContrast);
        assert_eq!(ThemeName::HighContrast.next(), ThemeName::Mono);
        assert_eq!(ThemeName::Mono.next(), ThemeName::Default);
    }

    #[test]
    fn parses_known_theme_names() {
        assert_eq!(ThemeName::parse("HC"), Some(ThemeName::HighContrast));
        assert_eq!(ThemeName::parse("no-color"), Some(ThemeName::Mono));
        assert_eq!(ThemeName::parse("unknown"), None);
    }

    #[test]
    fn mono_does_not_use_status_colors() {
        let theme = Theme::new(ThemeName::Mono);
        assert_eq!(theme.usage_color(0.1), theme.text);
        assert_eq!(theme.usage_color(0.95), theme.text);
    }
}
