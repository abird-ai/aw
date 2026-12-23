use aw::config::ThemeMode;
use ratatui::style::{Color, Modifier, Style};
use std::io::IsTerminal;

#[derive(Clone, Copy, Debug, Default)]
pub struct Palette {
    pub background: Color,
    pub surface: Color,
    pub foreground: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_foreground: Color,
    pub editor_background: Color,
    pub editor_foreground: Color,
    pub editor_muted: Color,
    pub code: Color,
    pub branch: Color,
    pub user_prompt_foreground: Color,
    pub user_prompt_background: Color,
    #[cfg(feature = "workspace")]
    pub success: Color,
    pub warning: Color,
    #[cfg(feature = "workspace")]
    pub danger: Color,
    pub selection_foreground: Color,
    pub selection_background: Color,
    pub tool_foreground: Color,
    pub tool_background: Color,
    pub tool_neutral_foreground: Color,
    pub tool_neutral_background: Color,
    pub tool_error_foreground: Color,
    pub tool_error_background: Color,
}

impl Palette {
    pub(super) fn plain(self) -> bool {
        self.accent == Color::Reset
    }

    pub(super) fn prompt_marker(self) -> &'static str {
        if self.plain() {
            "> "
        } else {
            "› "
        }
    }

    pub(super) fn assistant_marker(self) -> &'static str {
        if self.plain() {
            "* "
        } else {
            "• "
        }
    }

    pub fn base_style(self) -> Style {
        Style::default().fg(self.foreground).bg(self.background)
    }

    pub fn text_style(self) -> Style {
        Style::default().fg(self.foreground)
    }

    pub fn user_marker_style(self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    pub fn user_prompt_style(self) -> Style {
        Style::default()
            .fg(self.user_prompt_foreground)
            .bg(self.user_prompt_background)
            .add_modifier(Modifier::BOLD)
    }

    pub fn editor_style(self) -> Style {
        Style::default()
            .fg(self.editor_foreground)
            .bg(self.editor_background)
    }

    #[cfg(feature = "workspace")]
    pub fn tab_active_style(self) -> Style {
        self.user_marker_style().bg(self.selection_background)
    }

    pub fn thinking_style(self) -> Style {
        Style::default()
            .fg(self.muted)
            .add_modifier(Modifier::ITALIC)
    }

    pub fn error_style(self) -> Style {
        Style::default()
            .fg(self.tool_error_foreground)
            .add_modifier(Modifier::BOLD)
    }

    pub fn tool_style(self, tone: aw::presentation::ToolTone) -> Style {
        match tone {
            aw::presentation::ToolTone::Success => Style::default()
                .fg(self.tool_foreground)
                .bg(self.tool_background),
            aw::presentation::ToolTone::Failure => Style::default()
                .fg(self.tool_error_foreground)
                .bg(self.tool_error_background),
            aw::presentation::ToolTone::Neutral => Style::default()
                .fg(self.tool_neutral_foreground)
                .bg(self.tool_neutral_background),
        }
    }

    pub fn menu_style(self) -> Style {
        self.base_style().bg(self.surface)
    }

    pub fn menu_usage_style(self) -> Style {
        Style::default().fg(self.code)
    }

    pub fn menu_description_style(self) -> Style {
        Style::default().fg(self.muted)
    }

    pub fn menu_selected_style(self) -> Style {
        self.selected_style().fg(self.accent_foreground)
    }

    pub fn markdown_heading_style(self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    pub fn markdown_strong_style(self) -> Style {
        self.text_style().add_modifier(Modifier::BOLD)
    }

    pub fn markdown_emphasis_style(self) -> Style {
        self.text_style().add_modifier(Modifier::ITALIC)
    }

    pub fn markdown_code_style(self) -> Style {
        Style::default().fg(self.code)
    }

    pub fn code_block_style(self) -> Style {
        self.editor_style()
    }

    pub fn markdown_quote_style(self) -> Style {
        Style::default()
            .fg(self.muted)
            .add_modifier(Modifier::ITALIC)
    }

    pub fn markdown_link_style(self) -> Style {
        self.text_style().add_modifier(Modifier::UNDERLINED)
    }

    pub fn markdown_link_destination_style(self) -> Style {
        Style::default().fg(self.faint)
    }

    pub fn markdown_rule_style(self) -> Style {
        Style::default().fg(self.faint)
    }

    #[cfg(feature = "workspace")]
    pub fn scrollbar_track(self) -> Color {
        if self.background == Color::Reset {
            Color::DarkGray
        } else {
            self.faint
        }
    }

    #[cfg(feature = "workspace")]
    pub fn scrollbar_thumb(self) -> Color {
        self.accent
    }

    pub fn selected_style(self) -> Style {
        if self.background == Color::Reset {
            Style::default()
                .fg(self.foreground)
                .add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.selection_foreground)
                .bg(self.selection_background)
                .add_modifier(Modifier::BOLD)
        }
    }
}

pub fn palette(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::System => Palette {
            // Never guess the contrast of a terminal-owned canvas. Use a
            // matched foreground/background pair only inside the editor.
            background: Color::Reset,
            surface: Color::Reset,
            foreground: Color::Reset,
            muted: Color::Reset,
            faint: Color::DarkGray,
            accent: Color::Cyan,
            accent_foreground: Color::Reset,
            editor_background: Color::Black,
            editor_foreground: Color::White,
            editor_muted: Color::Gray,
            code: Color::Cyan,
            branch: Color::Magenta,
            user_prompt_foreground: Color::Reset,
            user_prompt_background: Color::Reset,
            #[cfg(feature = "workspace")]
            success: Color::Green,
            warning: Color::Yellow,
            #[cfg(feature = "workspace")]
            danger: Color::Red,
            selection_foreground: Color::Reset,
            selection_background: Color::Reset,
            tool_foreground: Color::Green,
            tool_background: Color::Reset,
            tool_neutral_foreground: Color::Reset,
            tool_neutral_background: Color::Reset,
            tool_error_foreground: Color::Red,
            tool_error_background: Color::Reset,
        },
        ThemeMode::Light => Palette {
            background: Color::Rgb(250, 250, 248),
            surface: Color::Rgb(239, 241, 240),
            foreground: Color::Rgb(29, 41, 45),
            muted: Color::Rgb(88, 100, 108),
            faint: Color::Rgb(101, 112, 119),
            accent: Color::Rgb(8, 107, 96),
            accent_foreground: Color::Rgb(29, 41, 45),
            editor_background: Color::Rgb(233, 236, 236),
            editor_foreground: Color::Rgb(29, 41, 45),
            editor_muted: Color::Rgb(88, 100, 108),
            code: Color::Rgb(35, 86, 138),
            branch: Color::Rgb(113, 89, 164),
            user_prompt_foreground: Color::Rgb(29, 41, 45),
            user_prompt_background: Color::Rgb(250, 250, 248),
            #[cfg(feature = "workspace")]
            success: Color::Rgb(39, 105, 70),
            warning: Color::Rgb(140, 84, 11),
            #[cfg(feature = "workspace")]
            danger: Color::Rgb(172, 56, 52),
            selection_foreground: Color::Rgb(29, 41, 45),
            selection_background: Color::Rgb(220, 236, 231),
            tool_foreground: Color::Rgb(39, 105, 70),
            tool_background: Color::Rgb(250, 250, 248),
            tool_neutral_foreground: Color::Rgb(59, 76, 84),
            tool_neutral_background: Color::Rgb(250, 250, 248),
            tool_error_foreground: Color::Rgb(172, 56, 52),
            tool_error_background: Color::Rgb(250, 250, 248),
        },
        ThemeMode::Dark => Palette {
            background: Color::Rgb(24, 25, 27),
            surface: Color::Rgb(29, 31, 34),
            foreground: Color::Rgb(230, 231, 230),
            muted: Color::Rgb(164, 168, 175),
            faint: Color::Rgb(142, 148, 157),
            accent: Color::Rgb(140, 222, 202),
            accent_foreground: Color::Rgb(230, 231, 230),
            editor_background: Color::Rgb(38, 41, 44),
            editor_foreground: Color::Rgb(230, 231, 230),
            editor_muted: Color::Rgb(164, 168, 175),
            code: Color::Rgb(172, 205, 246),
            branch: Color::Rgb(195, 179, 238),
            user_prompt_foreground: Color::Rgb(230, 231, 230),
            user_prompt_background: Color::Rgb(24, 25, 27),
            #[cfg(feature = "workspace")]
            success: Color::Rgb(155, 203, 165),
            warning: Color::Rgb(226, 188, 130),
            #[cfg(feature = "workspace")]
            danger: Color::Rgb(252, 145, 131),
            selection_foreground: Color::Rgb(230, 231, 230),
            selection_background: Color::Rgb(38, 53, 51),
            tool_foreground: Color::Rgb(155, 203, 165),
            tool_background: Color::Rgb(24, 25, 27),
            tool_neutral_foreground: Color::Rgb(190, 194, 198),
            tool_neutral_background: Color::Rgb(24, 25, 27),
            tool_error_foreground: Color::Rgb(252, 145, 131),
            tool_error_background: Color::Rgb(24, 25, 27),
        },
    }
}

/// Terminal color depth is a presentation capability, not an authority
/// claim. On a real 16/256-color TTY, approximate explicit RGB themes
/// instead of emitting unsupported 24-bit escape sequences. TestBackend and
/// noninteractive output retain exact RGB for reproducible visual fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorDepth {
    Ansi16,
    Ansi256,
    TrueColor,
}

fn terminal_depth() -> ColorDepth {
    if let Ok(override_depth) = std::env::var("AW_UI_COLOR_DEPTH") {
        match override_depth.as_str() {
            "16" => return ColorDepth::Ansi16,
            "256" => return ColorDepth::Ansi256,
            "truecolor" => return ColorDepth::TrueColor,
            _ => {} // Ignore unsupported values; never execute user text.
        }
    }
    if !std::io::stdout().is_terminal() {
        return ColorDepth::TrueColor;
    }
    let color_term = std::env::var("COLORTERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let term = std::env::var("TERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(color_term.as_str(), "truecolor" | "24bit")
        || term.contains("direct")
        || term.contains("truecolor")
    {
        ColorDepth::TrueColor
    } else if term.contains("256color") {
        ColorDepth::Ansi256
    } else {
        ColorDepth::Ansi16
    }
}

fn limited_color(value: Color, depth: ColorDepth) -> Color {
    let Color::Rgb(r, g, b) = value else {
        return value;
    };
    match depth {
        ColorDepth::TrueColor => value,
        ColorDepth::Ansi256 => {
            // The 6×6×6 cube collapses both neutral editor/canvas pairs.
            if r.max(g).max(b) - r.min(g).min(b) <= 18 {
                let gray = ((u16::from(r) + u16::from(g) + u16::from(b)) / 3) as u8;
                return Color::Indexed(match gray {
                    0..=3 => 16,
                    247.. => 231,
                    _ => 232 + (gray - 3) / 10,
                });
            }
            let cube = |channel: u8| -> u8 {
                if channel < 48 {
                    0
                } else if channel < 115 {
                    1
                } else {
                    ((u16::from(channel) - 35) / 40).min(5) as u8
                }
            };
            Color::Indexed(16 + 36 * cube(r) + 6 * cube(g) + cube(b))
        }
        ColorDepth::Ansi16 => {
            const CANDIDATES: [(u8, u8, u8, Color); 16] = [
                (0, 0, 0, Color::Black),
                (170, 0, 0, Color::Red),
                (0, 170, 0, Color::Green),
                (170, 85, 0, Color::Yellow),
                (0, 0, 170, Color::Blue),
                (170, 0, 170, Color::Magenta),
                (0, 170, 170, Color::Cyan),
                (170, 170, 170, Color::Gray),
                (85, 85, 85, Color::DarkGray),
                (255, 85, 85, Color::LightRed),
                (85, 255, 85, Color::LightGreen),
                (255, 255, 85, Color::LightYellow),
                (85, 85, 255, Color::LightBlue),
                (255, 85, 255, Color::LightMagenta),
                (85, 255, 255, Color::LightCyan),
                (255, 255, 255, Color::White),
            ];
            let distance = |v: (u8, u8, u8, Color)| {
                let dr = i32::from(r) - i32::from(v.0);
                let dg = i32::from(g) - i32::from(v.1);
                let db = i32::from(b) - i32::from(v.2);
                2 * dr * dr + 4 * dg * dg + 3 * db * db
            };
            CANDIDATES
                .iter()
                .min_by_key(|candidate| distance(**candidate))
                .expect("fixed palette has 16 colors")
                .3
        }
    }
}

impl Palette {
    fn limited(self, depth: ColorDepth, mode: ThemeMode) -> Self {
        let map = |color| limited_color(color, depth);
        if mode == ThemeMode::System {
            let mut system = self;
            system.accent = map(self.accent);
            let hint = std::env::var("COLORFGBG").ok();
            let light = colorfgbg_prefers_light(hint.as_deref());
            if depth != ColorDepth::Ansi16 {
                let pair = palette(if light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                });
                system.editor_background = map(pair.editor_background);
                system.editor_foreground = map(pair.editor_foreground);
                system.editor_muted = map(pair.editor_muted);
                if light || hint.as_deref().is_some_and(|s| s.ends_with(";0")) {
                    system.muted = system.editor_muted;
                    system.faint = map(pair.faint);
                    system.tool_neutral_foreground = map(pair.tool_neutral_foreground);
                    if self.accent == Color::Cyan {
                        system.accent = map(pair.accent);
                    }
                }
            } else if light {
                system.editor_background = Color::White;
                system.editor_foreground = Color::Black;
                system.editor_muted = Color::Black;
            }
            return system;
        }
        if depth == ColorDepth::TrueColor {
            return self;
        }
        let mut projected = Self {
            background: map(self.background),
            surface: map(self.surface),
            foreground: map(self.foreground),
            muted: map(self.muted),
            faint: map(self.faint),
            accent: map(self.accent),
            accent_foreground: map(self.accent_foreground),
            editor_background: map(self.editor_background),
            editor_foreground: map(self.editor_foreground),
            editor_muted: map(self.editor_muted),
            code: map(self.code),
            branch: map(self.branch),
            user_prompt_foreground: map(self.user_prompt_foreground),
            user_prompt_background: map(self.user_prompt_background),
            #[cfg(feature = "workspace")]
            success: map(self.success),
            warning: map(self.warning),
            #[cfg(feature = "workspace")]
            danger: map(self.danger),
            selection_foreground: map(self.selection_foreground),
            selection_background: map(self.selection_background),
            tool_foreground: map(self.tool_foreground),
            tool_background: map(self.tool_background),
            tool_neutral_foreground: map(self.tool_neutral_foreground),
            tool_neutral_background: map(self.tool_neutral_background),
            tool_error_foreground: map(self.tool_error_foreground),
            tool_error_background: map(self.tool_error_background),
        };
        if depth == ColorDepth::Ansi16 {
            // Fixed 16-color terminal palettes vary by emulator. Favor basic
            // legible foreground/background pairs over subtle, low-contrast
            // near-gray text shades in a limited-color environment.
            let dark = mode == ThemeMode::Dark;
            projected.foreground = if dark { Color::White } else { Color::Black };
            projected.background = if dark { Color::Black } else { Color::White };
            projected.muted = if dark { Color::Gray } else { Color::Black };
            projected.faint = projected.muted;
            projected.user_prompt_foreground = projected.foreground;
            projected.user_prompt_background = projected.background;
            projected.editor_foreground = projected.foreground;
            projected.editor_muted = projected.foreground;
            projected.editor_background = if dark { Color::DarkGray } else { Color::Gray };
            projected.selection_foreground = projected.foreground;
            projected.accent_foreground = projected.foreground;
            projected.selection_background = projected.editor_background;
            projected.code = if dark { Color::LightCyan } else { Color::Blue };
            projected.branch = if dark {
                Color::LightMagenta
            } else {
                Color::Magenta
            };
            if self.accent == palette(mode).accent {
                projected.accent = if dark { Color::LightCyan } else { Color::Cyan };
            }
            // Never collapse success and failure into one nearest-gray ANSI
            // code. Factual status words remain the primary distinction.
            projected.tool_foreground = if dark {
                Color::LightGreen
            } else {
                Color::Green
            };
            projected.tool_error_foreground = if dark { Color::LightRed } else { Color::Red };
            projected.tool_neutral_foreground = projected.muted;
            projected.warning = if dark {
                Color::LightYellow
            } else {
                Color::Yellow
            };
            #[cfg(feature = "workspace")]
            {
                projected.success = projected.tool_foreground;
                projected.danger = projected.tool_error_foreground;
            }
        }
        projected
    }
}

pub(super) fn color_disabled() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
        || std::env::var("TERM").is_ok_and(|value| value == "dumb")
}

/// Apply only already parsed/validated semantic accent metadata. A project
/// palette cannot inject terminal commands or modify status/color authority.
pub fn palette_for(ui: &aw::config::UiConfig) -> Palette {
    if ui.theme == ThemeMode::System
        && ui.theme_accent.is_none()
        && std::io::stdout().is_terminal()
        && color_disabled()
    {
        return Palette::default();
    }
    let mut resolved = palette(ui.theme);
    if let Some(hex) = &ui.theme_accent {
        // UiConfig::validate and the project theme parser enforce #RRGGBB.
        // On invalid runtime UI mutation, fail closed to the base scheme.
        if hex.len() == 7 && hex.starts_with('#') {
            if let Ok(rgb) = u32::from_str_radix(&hex[1..], 16) {
                resolved.accent = Color::Rgb(
                    ((rgb >> 16) & 255) as u8,
                    ((rgb >> 8) & 255) as u8,
                    (rgb & 255) as u8,
                );
            }
        }
    }
    resolved.limited(terminal_depth(), ui.theme)
}

/// Match the paired code/editor surface without changing the terminal canvas.
#[cfg(feature = "workspace")]
pub fn effective_syntax_theme(mode: ThemeMode) -> ThemeMode {
    match mode {
        ThemeMode::System => {
            if colorfgbg_prefers_light(std::env::var("COLORFGBG").ok().as_deref()) {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            }
        }
        other => other,
    }
}

fn colorfgbg_prefers_light(value: Option<&str>) -> bool {
    let Some(background) = value
        .and_then(|value| value.rsplit([';', ':']).next())
        .and_then(|value| value.trim().parse::<u8>().ok())
    else {
        return false;
    };
    matches!(background, 7 | 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_selected_named_semantic_accent_changes_one_palette_slot_only() {
        let mut ui = aw::config::UiConfig {
            theme: aw::config::ThemeMode::Light,
            ..Default::default()
        };
        let baseline = palette_for(&ui);
        ui.theme_accent = Some("#1199cc".into());
        ui.validate().unwrap();
        let themed = palette_for(&ui);
        assert_eq!(themed.accent, Color::Rgb(17, 153, 204));
        assert_eq!(themed.background, baseline.background);
        assert_eq!(themed.tool_background, baseline.tool_background);
        ui.theme_accent = Some("ESC[31m".into());
        assert!(ui.validate().is_err());
        assert_eq!(palette_for(&ui).accent, baseline.accent);
    }
    #[test]
    fn system_palette_keeps_terminal_foreground_and_background_authoritative() {
        let palette = palette(ThemeMode::System);
        assert_eq!(palette.background, Color::Reset);
        assert_eq!(palette.foreground, Color::Reset);
        assert_eq!(palette.user_prompt_background, Color::Reset);
        assert_eq!(palette.tool_background, Color::Reset);
        assert_eq!(palette.tool_neutral_background, Color::Reset);
        assert_eq!(palette.tool_error_background, Color::Reset);
        assert!(
            !matches!(palette.user_prompt_background, Color::Rgb(_, _, _)),
            "System semantic surfaces must not guess a fixed RGB terminal background"
        );
    }

    #[test]
    fn explicit_light_dark_and_system_have_bounded_16_256_truecolor_fallback() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let rgb = palette(mode);
            let full = rgb.limited(ColorDepth::TrueColor, mode);
            assert_eq!(full.foreground, rgb.foreground);
            assert!(matches!(full.foreground, Color::Rgb(_, _, _)));
            let indexed = rgb.limited(ColorDepth::Ansi256, mode);
            assert!(matches!(indexed.foreground, Color::Indexed(16..)));
            assert!(matches!(indexed.background, Color::Indexed(16..)));
            assert_ne!(indexed.background, indexed.editor_background);
            assert_ne!(indexed.editor_muted, indexed.editor_background);
            assert_ne!(indexed.foreground, indexed.background);
            let basic = rgb.limited(ColorDepth::Ansi16, mode);
            assert_eq!(
                basic.foreground,
                if mode == ThemeMode::Dark {
                    Color::White
                } else {
                    Color::Black
                }
            );
            assert_eq!(
                basic.background,
                if mode == ThemeMode::Dark {
                    Color::Black
                } else {
                    Color::White
                }
            );
            assert_ne!(basic.tool_foreground, basic.tool_error_foreground);
        }
        let system = palette(ThemeMode::System);
        for depth in [
            ColorDepth::Ansi16,
            ColorDepth::Ansi256,
            ColorDepth::TrueColor,
        ] {
            let selected = system.limited(depth, ThemeMode::System);
            assert_eq!(selected.foreground, Color::Reset);
            assert_eq!(selected.background, Color::Reset);
            assert_eq!(selected.user_prompt_background, Color::Reset);
            assert_ne!(selected.editor_foreground, selected.editor_background);
            assert_ne!(selected.editor_muted, selected.editor_background);
        }
        assert_eq!(
            limited_color(Color::Reset, ColorDepth::Ansi16),
            Color::Reset
        );
    }

    #[test]
    fn semantic_menu_and_tool_styles_are_distinct_in_explicit_themes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = palette(mode);
            let success = palette.tool_style(aw::presentation::ToolTone::Success);
            let failure = palette.tool_style(aw::presentation::ToolTone::Failure);
            let neutral = palette.tool_style(aw::presentation::ToolTone::Neutral);
            assert_ne!(success.fg, failure.fg);
            assert_ne!(success.fg, neutral.fg);
            assert_ne!(failure.fg, neutral.fg);
            for style in [success, failure, neutral, palette.user_prompt_style()] {
                assert_eq!(style.bg, Some(palette.background));
            }
            let selected = palette.menu_selected_style();
            assert_eq!(selected.bg, Some(palette.selection_background));
            assert_eq!(selected.fg, Some(palette.accent_foreground));
            assert_eq!(palette.menu_style().bg, Some(palette.surface));
            #[cfg(feature = "workspace")]
            {
                assert_ne!(palette.scrollbar_track(), palette.scrollbar_thumb());
                assert_eq!(palette.scrollbar_thumb(), palette.accent);
            }
        }
    }

    #[cfg(feature = "workspace")]
    #[test]
    fn colorfgbg_hint_distinguishes_common_light_and_dark_terminal_backgrounds() {
        assert!(colorfgbg_prefers_light(Some("0;15")));
        assert!(colorfgbg_prefers_light(Some("15;7")));
        assert!(!colorfgbg_prefers_light(Some("15;0")));
        assert!(!colorfgbg_prefers_light(None));
    }
}
