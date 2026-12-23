use super::{
    editor::{edit_key, is_plain_enter, EditMode},
    theme::Palette,
};
use crate::tui::commands::{canonical_slash_name, cycle_selection};
use aw_editor::Editor;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Category {
    Actions,
    Windows,
    Files,
    Sessions,
    Terminals,
    Commands,
    Agents,
}

impl Category {
    pub(crate) const ALL: [Self; 7] = [
        Self::Actions,
        Self::Windows,
        Self::Files,
        Self::Sessions,
        Self::Terminals,
        Self::Commands,
        Self::Agents,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Actions => "Actions",
            Self::Windows => "Windows",
            Self::Files => "Files",
            Self::Sessions => "Sessions",
            Self::Terminals => "Terminals",
            Self::Commands => "Commands",
            Self::Agents => "Agents",
        }
    }

    pub(crate) const fn prefix(self) -> char {
        match self {
            Self::Actions => '>',
            Self::Windows => '!',
            Self::Files => '@',
            Self::Sessions => '#',
            Self::Terminals => '$',
            Self::Commands => '/',
            Self::Agents => '&',
        }
    }

    pub(crate) const fn from_prefix(value: char) -> Option<Self> {
        match value {
            '>' => Some(Self::Actions),
            '!' => Some(Self::Windows),
            '@' => Some(Self::Files),
            '#' => Some(Self::Sessions),
            '$' => Some(Self::Terminals),
            '/' => Some(Self::Commands),
            '&' => Some(Self::Agents),
            _ => None,
        }
    }

    /// ANSI markers for mixed results on a terminal-owned canvas.
    pub(crate) fn color(self) -> Color {
        let colors = super::theme::palette(aw::config::ThemeMode::System);
        match self {
            Self::Actions | Self::Windows | Self::Commands => colors.muted,
            Self::Files | Self::Terminals => colors.code,
            Self::Agents | Self::Sessions => colors.branch,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Query<'a> {
    pub(crate) category: Option<Category>,
    pub(crate) text: &'a str,
}

pub(crate) fn parse(input: &str) -> Query<'_> {
    let input = input.trim_start();
    let Some(first) = input.chars().next() else {
        return Query {
            category: None,
            text: "",
        };
    };
    if let Some(category) = Category::from_prefix(first) {
        let offset = first.len_utf8();
        return Query {
            category: Some(category),
            text: input[offset..].trim_start(),
        };
    }
    Query {
        category: None,
        text: input,
    }
}

pub(crate) fn with_category(input: &str, category: Option<Category>) -> String {
    let parsed = parse(input);
    match category {
        Some(category) if parsed.text.is_empty() => category.prefix().to_string(),
        Some(category) => format!("{}{}", category.prefix(), parsed.text),
        None => parsed.text.to_owned(),
    }
}

pub(crate) fn step(selection: usize, len: usize, forward: bool) -> usize {
    cycle_selection(selection, len, forward)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlashResolution {
    pub(crate) command: String,
    pub(crate) has_args: bool,
}

pub(crate) fn resolve_slash(input: &str, selected: &str) -> SlashResolution {
    let base = selected.trim_end();
    let input = input.trim();
    let (typed_verb, typed_rest) = input.split_once(' ').unwrap_or((input, ""));
    let typed_canonical = canonical_slash_name(typed_verb).unwrap_or(typed_verb);
    let args = if typed_canonical == base {
        typed_rest.trim()
    } else {
        ""
    };
    SlashResolution {
        command: if args.is_empty() {
            base.to_owned()
        } else {
            format!("{base} {args}")
        },
        has_args: !args.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_are_one_to_one_and_commands_use_slash() {
        for category in Category::ALL {
            assert_eq!(Category::from_prefix(category.prefix()), Some(category));
        }
        assert_eq!(Category::Commands.prefix(), '/');
        assert_eq!(Category::Actions.prefix(), '>');
        assert_eq!(Category::Windows.prefix(), '!');
    }

    #[test]
    fn parse_and_rewrite_preserve_only_the_query_body() {
        let parsed = parse("/think high");
        assert_eq!(parsed.category, Some(Category::Commands));
        assert_eq!(parsed.text, "think high");
        assert_eq!(
            with_category("/think high", Some(Category::Actions)),
            ">think high"
        );
        assert_eq!(with_category("#session", None), "session");
    }

    #[test]
    fn slash_alias_resolution_preserves_inline_arguments() {
        assert_eq!(
            resolve_slash("side what changed?", "btw "),
            SlashResolution {
                command: "btw what changed?".into(),
                has_args: true,
            }
        );
        assert_eq!(
            resolve_slash("clone feature-x", "fork "),
            SlashResolution {
                command: "fork feature-x".into(),
                has_args: true,
            }
        );
        assert_eq!(
            resolve_slash("open", "resume"),
            SlashResolution {
                command: "resume".into(),
                has_args: false,
            }
        );
    }

    #[test]
    fn selection_wraps_both_directions() {
        assert_eq!(step(0, 6, false), 5);
        assert_eq!(step(5, 6, true), 0);
        assert_eq!(step(0, 0, true), 0);
    }
}

/// A palette owns its query, never the invoking composer or pane focus.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    editor: Editor,
    selected: Option<usize>,
    selected_key: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    Close,
    Complete(usize),
    Activate(usize),
    /// A newly typed nonempty query has no result. Adapters may pass explicit
    /// command text to an existing dispatcher; a disappeared selection never
    /// produces this intent.
    Unmatched,
    Changed,
    Handled,
}

pub(crate) fn is_open_key(key: &KeyEvent) -> bool {
    key.code == KeyCode::F(1)
        || (key
            .modifiers
            .contains(KeyModifiers::CONTROL | KeyModifiers::SHIFT)
            && matches!(key.code, KeyCode::Char('P' | 'p')))
}

impl State {
    pub(crate) fn text(&self) -> &str {
        self.editor.text()
    }
    pub(crate) fn selected(&self, len: usize) -> Option<usize> {
        self.selected
            .filter(|_| len > 0)
            .map(|index| index.min(len - 1))
    }
    #[cfg(any(feature = "workspace", test))]
    pub(crate) fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.selected_key = None;
    }
    /// Bind to provider identity after a deliberate selection/query change;
    /// same-query publications relocate that identity or explicitly disarm it.
    pub(crate) fn reconcile(&mut self, keys: &[String]) {
        if let Some(key) = self.selected_key.as_ref() {
            self.selected = keys.iter().position(|candidate| candidate == key);
            if self.selected.is_none() {
                self.selected_key = None;
            }
        } else if let Some(index) = self.selected {
            self.selected_key = keys.get(index).cloned();
        }
    }
    pub(crate) fn set(&mut self, text: impl Into<String>) -> Result<(), aw_editor::EditorError> {
        self.editor.set(text)?;
        self.selected = (!parse(self.text()).text.trim().is_empty()).then_some(0);
        self.selected_key = None;
        Ok(())
    }
    pub(crate) fn paste(&mut self, text: &str) -> Result<(), aw_editor::EditorError> {
        // Bracketed paste cannot create a multiline command or mutate the composer.
        let text = text.replace(['\n', '\r', '\t'], " ");
        self.editor.insert(&text)?;
        self.selected = (!parse(self.text()).text.trim().is_empty()).then_some(0);
        self.selected_key = None;
        Ok(())
    }
    pub(crate) fn category(&mut self, category: Category) -> Result<(), aw_editor::EditorError> {
        let next = (parse(self.text()).category != Some(category)).then_some(category);
        self.set(with_category(self.text(), next))
    }
    pub(crate) fn key(
        &mut self,
        key: KeyEvent,
        len: usize,
    ) -> Result<Intent, aw_editor::EditorError> {
        if is_open_key(&key) {
            return Ok(Intent::Handled);
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            if let KeyCode::Char(digit @ '1'..='7') = key.code {
                self.category(Category::ALL[(digit as u8 - b'1') as usize])?;
                return Ok(Intent::Changed);
            }
        }
        match key.code {
            KeyCode::Esc => Ok(Intent::Close),
            KeyCode::Up | KeyCode::Down => {
                self.selected_key = None;
                self.selected = if len == 0 {
                    None
                } else {
                    Some(match self.selected(len) {
                        Some(index) => step(index, len, key.code == KeyCode::Down),
                        None if key.code == KeyCode::Up => len - 1,
                        None => 0,
                    })
                };
                Ok(Intent::Handled)
            }
            KeyCode::Tab => Ok(self
                .selected(len)
                .map(Intent::Complete)
                .unwrap_or(Intent::Handled)),
            _ if is_plain_enter(&key) => {
                Ok(self.selected(len).map(Intent::Activate).unwrap_or_else(|| {
                    if len == 0
                        && self.selected.is_some()
                        && !parse(self.text()).text.trim().is_empty()
                    {
                        Intent::Unmatched
                    } else {
                        Intent::Handled
                    }
                }))
            }
            _ => {
                let before = self.text().to_owned();
                edit_key(&mut self.editor, key, EditMode::SingleLine)?;
                if self.text() != before {
                    self.selected = (!parse(self.text()).text.trim().is_empty()).then_some(0);
                    self.selected_key = None;
                    Ok(Intent::Changed)
                } else {
                    Ok(Intent::Handled)
                }
            }
        }
    }
}

pub(crate) struct Row<'a> {
    pub(crate) category: Category,
    pub(crate) label: &'a str,
    pub(crate) description: &'a str,
    pub(crate) shortcut: &'a str,
}

#[derive(Default)]
pub(crate) struct Geometry {
    pub(crate) categories: Vec<(Rect, Category)>,
    pub(crate) rows: Vec<(Rect, usize)>,
    pub(crate) cursor: Option<(u16, u16)>,
}

/// Shared single-line controls. Each caller owns its input, selection and effects.
pub(crate) mod menu {
    use super::*;
    use unicode_segmentation::UnicodeSegmentation;

    /// Bounded, borderless page for stand-alone choosers.
    pub(crate) fn page(frame: &mut Frame<'_>, colors: Palette, height: u16) -> Rect {
        let area = frame.area();
        frame.buffer_mut().set_style(area, colors.base_style());
        let x = if area.width >= 60 {
            3
        } else {
            u16::from(area.width >= 26)
        };
        let y = u16::from(area.height >= 12);
        let width = (area.width - 2 * x).min(100);
        let height = (area.height - 2 * y).min(height);
        Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        )
    }

    pub(crate) fn row(area: Rect, offset: u16) -> Rect {
        Rect::new(
            area.x,
            area.y + offset.min(area.height),
            area.width,
            u16::from(offset < area.height),
        )
    }

    pub(crate) fn window(len: usize, selected: usize, height: u16) -> std::ops::Range<usize> {
        let count = usize::from(height).min(len);
        let start = selected.saturating_sub(count / 2).min(len - count);
        start..start + count
    }

    pub(crate) fn heading(
        frame: &mut Frame<'_>,
        area: Rect,
        title: Line<'_>,
        right: &str,
        colors: Palette,
    ) {
        let fits = title.width() + 3 + right.width() <= usize::from(area.width);
        frame.render_widget(title, area);
        if fits {
            frame.render_widget(
                Line::from(Span::styled(right, colors.muted)).right_aligned(),
                area,
            );
        }
    }

    pub(crate) fn tail(text: &str, width: usize) -> &str {
        let mut start = text.len();
        let mut cells = 0;
        for (offset, grapheme) in text.grapheme_indices(true).rev() {
            cells += grapheme.width();
            if cells > width {
                break;
            }
            start = offset;
        }
        &text[start..]
    }

    /// Keep the caret in view without wrapping a long query onto an empty row.
    pub(crate) fn field(
        frame: &mut Frame<'_>,
        area: Rect,
        colors: Palette,
        editor: &Editor,
        placeholder: &str,
        prefix: Option<char>,
    ) -> Option<(u16, u16)> {
        if area.is_empty() {
            return None;
        }
        let marker = if area.width >= 4 {
            colors.prompt_marker()
        } else {
            ""
        };
        let width = usize::from(area.width) - marker.width();
        let (left, right) = editor.text().split_at(editor.cursor());
        let left = aw_editor::display(left).replace('\n', " ");
        let visible = tail(&left, width - 1);
        let cells = visible.width();
        let mut line = vec![Span::styled(marker, colors.user_marker_style())];
        if editor.is_empty() {
            line.push(Span::styled(placeholder, colors.editor_muted));
        } else {
            let mut text = visible;
            if let Some(ch) =
                prefix.filter(|&ch| left.len() == visible.len() && text.starts_with(ch))
            {
                line.push(Span::styled(ch.to_string(), colors.branch));
                text = &text[ch.len_utf8()..];
            }
            line.push(Span::raw(text));
            line.push(Span::raw(aw_editor::display(right).replace('\n', " ")));
        }
        frame.render_widget(
            Paragraph::new(Line::from(line)).style(colors.editor_style()),
            area,
        );
        let caret = (area.x + marker.width() as u16 + cells as u16, area.y);
        frame.set_cursor_position(caret);
        Some(caret)
    }

    pub(crate) fn hints(frame: &mut Frame<'_>, area: Rect, colors: Palette, keys: &[(&str, &str)]) {
        let mut spans = Vec::new();
        let mut used = 0;
        let gap = if area.width >= 50 { "    " } else { "  " };
        let key_label = |key| match key {
            "↑↓" if colors.plain() => "Up/Down",
            "Alt+1–7" if colors.plain() => "Alt+1-7",
            other => other,
        };
        let compact = keys
            .iter()
            .take(3)
            .map(|&(key, action)| key_label(key).width() + 1 + action.width() + gap.len())
            .sum::<usize>()
            .saturating_sub(gap.len())
            > usize::from(area.width);
        for &(key, action) in keys.iter().take(if compact { 3 } else { keys.len() }) {
            let key = key_label(key);
            let space = if used == 0 { "" } else { gap };
            used += space.len() + key.width() + if compact { 0 } else { 1 + action.width() };
            if used > usize::from(area.width) {
                break;
            }
            spans.extend([Span::raw(space), Span::styled(key, colors.foreground)]);
            if !compact {
                spans.push(Span::styled(format!(" {action}"), colors.muted));
            }
        }
        frame.render_widget(Line::from(spans), area);
    }

    /// Session and provider model lists reserve a real query and selection row
    /// before allocating the title, note, and key hints.
    pub(crate) fn search_page(
        frame: &mut Frame<'_>,
        area: Rect,
        colors: Palette,
        title: (Line<'_>, &str),
        input: (&Editor, &str),
        note: &str,
        keys: &[(&str, &str)],
    ) -> Rect {
        if area.is_empty() {
            return area;
        }
        let gap = u16::from(area.height >= 10);
        let header = u16::from(area.height >= 4);
        let footer = u16::from(area.height >= 3);
        let preview = u16::from(area.height >= 7);
        if header != 0 {
            heading(frame, row(area, 0), title.0, title.1, colors);
        }
        field(
            frame,
            row(area, header + gap),
            colors,
            input.0,
            input.1,
            None,
        );
        let top = header + 1 + 2 * gap;
        let list = Rect {
            y: area.y + top,
            height: area.height - top - preview - footer - 2 * gap,
            ..area
        };
        if preview != 0 {
            cell(
                frame,
                row(area, top + list.height + gap),
                note,
                Style::default().fg(colors.muted),
            );
        }
        if footer != 0 {
            hints(frame, row(area, area.height - 1), colors, keys);
        }
        list
    }

    /// Clip individual columns, never the whole row (which would hide the value).
    pub(crate) fn cell(frame: &mut Frame<'_>, area: Rect, text: &str, style: Style) {
        if area.is_empty() {
            return;
        }
        let mut text = aw_editor::display(text).replace('\n', " ");
        if text.width() > usize::from(area.width) && area.width > 1 {
            text = crate::tui::agent_chrome::truncate_cells(&text, usize::from(area.width) - 1);
            text.push('…');
        }
        frame.render_widget(Line::styled(text, style), area);
    }

    pub(crate) fn choice(
        frame: &mut Frame<'_>,
        area: Rect,
        colors: Palette,
        selected: bool,
        label: &str,
        column: u16,
        detail: Span<'_>,
    ) {
        let marker = 2.min(area.width.saturating_sub(1));
        if selected {
            frame.buffer_mut().set_style(area, colors.selected_style());
            if marker > 0 {
                frame.render_widget(
                    Span::styled(colors.prompt_marker(), colors.user_marker_style()),
                    area,
                );
            }
        }
        let mut label_area = Rect::new(area.x + marker, area.y, area.width - marker, area.height);
        if column > marker + 1 && column < area.width && !detail.content.is_empty() {
            label_area.width = column - marker - 1;
            cell(
                frame,
                Rect::new(area.x + column, area.y, area.width - column, area.height),
                &detail.content,
                detail.style,
            );
        }
        cell(
            frame,
            label_area,
            label,
            if selected {
                Style::default()
            } else {
                colors.text_style()
            },
        );
    }
}

fn categories(
    frame: &mut Frame<'_>,
    area: Rect,
    colors: Palette,
    active: Option<Category>,
    geometry: &mut Geometry,
) {
    let count = Category::ALL.len() as u16;
    if area.width < count {
        return;
    }
    let full_width: u16 = Category::ALL
        .iter()
        .map(|c| c.label().len() as u16 + 2)
        .sum();
    let full = area.width >= full_width + (count - 1) * 2;
    let extra = active.map_or(0, |c| c.label().len() as u16 + 1);
    let expand = area.width >= count * 2 - 1 + extra;
    let used = if full {
        full_width
    } else if expand {
        count + extra
    } else {
        count
    };
    let gap = ((area.width - used) / (count - 1)).min(3);
    let mut x = area.x;
    for category in Category::ALL {
        let current = active == Some(category);
        let label = if full || (current && expand) {
            format!("{} {}", category.prefix(), category.label())
        } else {
            category.prefix().to_string()
        };
        let rect = Rect::new(x, area.y, label.len() as u16, 1);
        let style = if current {
            colors.user_marker_style()
        } else {
            Style::default().fg(colors.muted)
        };
        frame.render_widget(Span::styled(label, style), rect);
        geometry.categories.push((rect, category));
        x = rect.right().saturating_add(gap);
    }
}

/// Draw only inside the caller's owned viewport. Painted rectangles are also
/// the mouse targets; the adapter retains all command and navigation authority.
pub(crate) fn draw(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    rows: &[Row<'_>],
    ui: &aw::config::UiConfig,
    empty: &str,
    hint: Option<&str>,
) -> Geometry {
    let mut geometry = Geometry::default();
    if area.is_empty() {
        return geometry;
    }
    let colors = super::theme::palette_for(ui);
    let width = if area.width >= 52 {
        (area.width - 6).min(92)
    } else {
        area.width
    };
    let height = area.height.min(13 + rows.len().clamp(1, 11) as u16);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame
        .buffer_mut()
        .set_style(area, Style::default().add_modifier(Modifier::DIM));
    frame.render_widget(Clear, rect);
    let block = if width >= 34 && height >= 10 && !colors.plain() {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors.faint))
    } else {
        Block::default()
    }
    .style(colors.menu_style());
    let inner = block.inner(rect).inner(Margin::new(
        if width >= 52 {
            2
        } else {
            u16::from(width >= 24)
        },
        0,
    ));
    frame.render_widget(block, rect);
    let h = inner.height;
    let roomy = u16::from(h >= 15 || (h >= 12 && rows.len() <= usize::from(h - 11)));
    let header = u16::from(h >= 5);
    let input_y = header + roomy;
    let tabs = u16::from(h >= 6 && inner.width >= Category::ALL.len() as u16);
    let list_y = input_y + 1 + roomy + tabs + roomy;
    let footer = u16::from(h >= 4);
    let detail = if rows.is_empty() {
        0
    } else if h >= 11 {
        2
    } else {
        u16::from(h >= 8)
    };
    let list = Rect {
        y: inner.y + list_y,
        height: h - list_y - footer - detail - 2 * roomy,
        ..inner
    };
    let selected = state.selected(rows.len());
    let active = parse(state.text()).category;
    if header != 0 {
        let count = match selected {
            Some(i) => format!("{} / {}", i + 1, rows.len()),
            None => format!("{} results", rows.len()),
        };
        let right = if inner.width >= 46 {
            format!("{count}    Esc close")
        } else {
            count
        };
        menu::heading(
            frame,
            menu::row(inner, 0),
            Line::styled("Command Palette", colors.markdown_strong_style()),
            &right,
            colors,
        );
    }
    geometry.cursor = menu::field(
        frame,
        menu::row(inner, input_y),
        colors,
        &state.editor,
        "Search…",
        active.map(Category::prefix),
    );
    if tabs != 0 {
        categories(
            frame,
            menu::row(inner, input_y + 1 + roomy),
            colors,
            active,
            &mut geometry,
        );
    }
    if rows.is_empty() {
        frame.render_widget(
            Paragraph::new(empty)
                .style(Style::default().fg(colors.muted))
                .wrap(Wrap { trim: true }),
            list,
        );
    }
    let visible = menu::window(rows.len(), selected.unwrap_or_default(), list.height);
    let shortcut = if list.width >= 56
        && rows[visible.clone()]
            .iter()
            .any(|row| !row.shortcut.is_empty())
    {
        16
    } else {
        0
    };
    let width = list.width - shortcut;
    let column = if width >= 34 {
        (width * 2 / 5).min(30)
    } else {
        0
    };
    for (rect, index) in list.rows().zip(visible) {
        let row = &rows[index];
        let current = selected == Some(index);
        let content = Rect { width, ..rect };
        let mixed;
        let label = if active.is_none() && row.category != Category::Commands {
            mixed = format!("{} {}", row.category.prefix(), row.label);
            &mixed
        } else {
            row.label
        };
        menu::choice(
            frame,
            content,
            colors,
            current,
            label,
            column,
            Span::styled(row.description, colors.muted),
        );
        if active.is_none()
            && colors.background == Color::Reset
            && !colors.plain()
            && !current
            && rect.width >= 4
        {
            frame.render_widget(
                Span::styled(row.category.prefix().to_string(), row.category.color()),
                Rect::new(rect.x + 2, rect.y, 1, 1),
            );
        }
        if shortcut != 0 {
            let key = Rect::new(content.right() + 1, rect.y, shortcut - 1, 1);
            if current {
                frame.buffer_mut().set_style(key, colors.selected_style());
            }
            menu::cell(frame, key, row.shortcut, Style::default().fg(colors.muted));
        }
        geometry.rows.push((rect, index));
    }
    if let Some(row) = selected.filter(|_| detail > 0).map(|i| &rows[i]) {
        let area = Rect {
            y: list.bottom() + roomy,
            height: detail,
            ..inner
        };
        let mut lines = Vec::new();
        if let Some(hint) = hint.filter(|s| detail > 1 && s.width() + 2 <= usize::from(area.width))
        {
            lines.push(Line::from(vec![
                Span::styled(if colors.plain() { "> " } else { "↗ " }, colors.accent),
                Span::styled(hint, colors.foreground),
            ]));
        } else if detail > 1 && shortcut == 0 && !row.shortcut.is_empty() {
            lines.push(Line::styled(
                aw_editor::display(row.shortcut),
                colors.accent,
            ));
        }
        lines.push(Line::styled(
            aw_editor::display(row.description),
            colors.muted,
        ));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
    }
    if footer != 0 {
        let mut keys = vec![
            ("↑↓", "move"),
            ("Enter", "select"),
            ("Esc", "close"),
            ("Alt+1–7", "category"),
        ];
        if selected.is_some_and(|i| rows[i].category == Category::Commands) {
            keys.push(("Tab", "complete"));
        }
        menu::hints(frame, menu::row(inner, h - 1), colors, &keys);
    }
    geometry
}

#[derive(Clone, Debug)]
enum MinimalTarget {
    Settings,
    Keymap,
    Thinking,
    Tools,
    Current,
    Slash(String),
}
struct MinimalItem {
    category: Category,
    label: String,
    description: String,
    shortcut: &'static str,
    target: MinimalTarget,
}

fn minimal_items(context: &super::inline::ComposerContext<'_>, query: &str) -> Vec<MinimalItem> {
    let parsed = parse(query);
    let include = |category| parsed.category.is_none_or(|active| active == category);
    let mut items = Vec::new();
    if include(Category::Actions) {
        for (label, description, shortcut, target) in [
            (
                "Settings",
                "Presentation preferences",
                "",
                MinimalTarget::Settings,
            ),
            (
                "Keyboard shortcuts",
                "Show the existing shortcut summary",
                "",
                MinimalTarget::Keymap,
            ),
            (
                "Toggle thinking",
                "Expand or collapse thinking activity",
                "F6",
                MinimalTarget::Thinking,
            ),
            (
                "Toggle tool details",
                "Expand or collapse tool details",
                "F7",
                MinimalTarget::Tools,
            ),
            (
                "Focus current Agent",
                "Return to this Agent's composer",
                "",
                MinimalTarget::Current,
            ),
        ] {
            if label.to_lowercase().contains(&parsed.text.to_lowercase()) {
                items.push(MinimalItem {
                    category: Category::Actions,
                    label: label.into(),
                    description: description.into(),
                    shortcut,
                    target,
                });
            }
        }
        #[cfg(feature = "workspace")]
        for (label, command) in [
            ("Open Workspace", "/workspace"),
            ("Sessions", "/sessions"),
            ("Command Center", "/center"),
            ("Automations", "/automations"),
            ("Machines", "/machines"),
        ] {
            if label.to_lowercase().contains(&parsed.text.to_lowercase()) {
                if let Some(spec) = super::commands::exact_slash_command(command, false) {
                    items.push(MinimalItem {
                        category: Category::Actions,
                        label: label.into(),
                        description: spec.description.into(),
                        shortcut: command,
                        target: MinimalTarget::Slash(spec.name.into()),
                    });
                }
            }
        }
    }
    if include(Category::Commands) {
        for spec in super::commands::slash_matches(&format!("/{}", parsed.text), false) {
            items.push(MinimalItem {
                category: Category::Commands,
                label: format!("/{}", spec.name),
                description: spec.description.into(),
                shortcut: "",
                target: MinimalTarget::Slash(if spec.supports_inline_args {
                    format!("{} ", spec.name)
                } else {
                    spec.name.into()
                }),
            });
        }
    }
    for (category, label, description) in [
        (
            Category::Agents,
            format!("{} · {}", context.agent, context.session),
            format!("Current Agent · branch {}", context.branch),
        ),
        (
            Category::Sessions,
            context.session.to_owned(),
            format!("Current session · branch {}", context.branch),
        ),
    ] {
        if include(category)
            && format!("{label} {description}")
                .to_lowercase()
                .contains(&parsed.text.to_lowercase())
        {
            items.push(MinimalItem {
                category,
                label,
                description,
                shortcut: "",
                target: MinimalTarget::Current,
            });
        }
    }
    items
}

pub(crate) fn draw_minimal(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    context: &super::inline::ComposerContext<'_>,
    ui: &aw::config::UiConfig,
) -> Geometry {
    let items = minimal_items(context, state.text());
    let rows = items
        .iter()
        .map(|item| Row {
            category: item.category,
            label: &item.label,
            description: &item.description,
            shortcut: item.shortcut,
        })
        .collect::<Vec<_>>();
    let empty = match parse(state.text()).category {
        Some(Category::Files) => "File navigation is available in Workspace",
        Some(Category::Windows) => "Window navigation is available in Workspace",
        Some(Category::Terminals) => "Terminal navigation is available in Workspace",
        _ => "No matching commands or current Agent",
    };
    let hint = state
        .selected(rows.len())
        .and_then(|i| match rows[i].category {
            Category::Agents | Category::Sessions => Some("Return to this Agent’s composer"),
            Category::Commands => {
                super::commands::exact_slash_command(rows[i].label, false).map(|spec| spec.usage)
            }
            _ => None,
        });
    draw(frame, area, state, &rows, ui, empty, hint)
}

pub(crate) enum MinimalInput {
    Pass,
    Handled,
    Command(String),
}

/// Local presentation actions stay here; host commands leave through the
/// existing ReadOutcome dispatch boundary, never a second command dispatcher.
#[allow(clippy::too_many_arguments)]
pub(crate) fn minimal_key(
    menu: &mut Option<State>,
    key: KeyEvent,
    context: &super::inline::ComposerContext<'_>,
    busy: bool,
    ui: &mut aw::config::UiConfig,
    settings: &mut Option<super::settings::SettingsState>,
    keymap: &mut bool,
    notice: &mut String,
) -> aw::Result<MinimalInput> {
    if is_open_key(&key) {
        menu.get_or_insert_with(State::default);
        notice.clear();
        return Ok(MinimalInput::Handled);
    }
    let Some(state) = menu.as_mut() else {
        return Ok(MinimalInput::Pass);
    };
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        if busy {
            return Ok(MinimalInput::Pass);
        }
        *menu = None;
        return Ok(MinimalInput::Handled);
    }
    let items = minimal_items(context, state.text());
    state.reconcile(
        &items
            .iter()
            .map(|item| format!("{}:{:?}", item.category.prefix(), item.target))
            .collect::<Vec<_>>(),
    );
    let intent = state
        .key(key, items.len())
        .map_err(|error| aw::Error::Config(error.to_string()))?;
    match intent {
        Intent::Close => *menu = None,
        Intent::Activate(index) | Intent::Complete(index) => {
            let item = &items[index];
            if let MinimalTarget::Slash(command) = &item.target {
                let resolved = resolve_slash(parse(state.text()).text, command);
                if matches!(intent, Intent::Complete(_))
                    || (command.ends_with(' ') && !resolved.has_args)
                {
                    state
                        .set(format!(
                            "/{}",
                            if resolved.has_args {
                                resolved.command
                            } else {
                                command.clone()
                            }
                        ))
                        .map_err(|error| aw::Error::Config(error.to_string()))?;
                    return Ok(MinimalInput::Handled);
                }
                if busy && resolved.command != "settings" {
                    *notice = "This command is available after the current turn settles; no command queued".into();
                    return Ok(MinimalInput::Handled);
                }
                match resolved.command.as_str() {
                    "settings" => {
                        *settings = Some(super::settings::SettingsState::default());
                        *keymap = false;
                    }
                    _ => {
                        *menu = None;
                        return Ok(MinimalInput::Command(format!("/{}", resolved.command)));
                    }
                }
            } else if matches!(intent, Intent::Activate(_)) {
                match item.target {
                    MinimalTarget::Settings => {
                        *settings = Some(super::settings::SettingsState::default());
                        *keymap = false;
                    }
                    MinimalTarget::Keymap => {
                        *settings = None;
                        *keymap = true;
                    }
                    MinimalTarget::Thinking => ui.show_thinking = !ui.show_thinking,
                    MinimalTarget::Tools => ui.show_tool_calls = !ui.show_tool_calls,
                    MinimalTarget::Current => {
                        *settings = None;
                        *keymap = false;
                    }
                    MinimalTarget::Slash(_) => unreachable!(),
                }
            } else {
                return Ok(MinimalInput::Handled);
            }
            *menu = None;
        }
        _ => {}
    }
    Ok(MinimalInput::Handled)
}

#[cfg(test)]
mod behavior_tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    fn context() -> super::super::inline::ComposerContext<'static> {
        super::super::inline::ComposerContext {
            choices: Default::default(),
            resources: Default::default(),
            cwd: "/fixture",
            profile: "fixture",
            provider: "fixture",
            effort: "",
            model: "fixture",
            agent: "work",
            branch: "work",
            tools: "off",
            session: "session-17",
            state: "running",
            session_tps: None,
        }
    }
    #[derive(Default)]
    struct Harness {
        menu: Option<State>,
        ui: aw::config::UiConfig,
        settings: Option<super::super::settings::SettingsState>,
        keymap: bool,
        notice: String,
        busy: bool,
    }
    impl Harness {
        fn key(&mut self, key: KeyEvent) -> MinimalInput {
            minimal_key(
                &mut self.menu,
                key,
                &context(),
                self.busy,
                &mut self.ui,
                &mut self.settings,
                &mut self.keymap,
                &mut self.notice,
            )
            .unwrap()
        }
        fn query(&mut self, text: &str) {
            self.menu.as_mut().unwrap().set(text).unwrap();
        }
    }

    #[test]
    fn empty_palette_requires_deliberate_selection_and_wraps() {
        let mut state = State::default();
        assert_eq!(state.key(key(KeyCode::Enter), 3).unwrap(), Intent::Handled);
        assert_eq!(state.key(key(KeyCode::Tab), 3).unwrap(), Intent::Handled);
        state.key(key(KeyCode::Up), 3).unwrap();
        assert_eq!(state.selected(3), Some(2));
        state.key(key(KeyCode::Down), 3).unwrap();
        assert_eq!(state.selected(3), Some(0));
        assert_eq!(
            state.key(key(KeyCode::Enter), 3).unwrap(),
            Intent::Activate(0)
        );
        state.set("/").unwrap();
        assert_eq!(state.selected(3), None);
        state.set("/status").unwrap();
        assert_eq!(state.selected(3), Some(0));
        state.key(key(KeyCode::Down), 0).unwrap();
        assert_eq!(state.selected(0), None);
        state.select(99);
        assert_eq!(state.selected(2), Some(1));
        state.set("quit-discard").unwrap();
        assert_eq!(
            state.key(key(KeyCode::Enter), 0).unwrap(),
            Intent::Unmatched
        );
        state.reconcile(&["actual-destination".into()]);
        state.reconcile(&[]);
        assert_eq!(state.key(key(KeyCode::Enter), 0).unwrap(), Intent::Handled);
        assert_eq!(
            state
                .key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT), 2)
                .unwrap(),
            Intent::Handled
        );
    }

    #[test]
    fn category_rewrite_and_repeated_chord_preserve_query_and_caret() {
        let mut state = State::default();
        state.set("/think high").unwrap();
        state
            .key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT), 1)
            .unwrap();
        assert_eq!(state.text(), ">think high");
        state
            .key(KeyEvent::new(KeyCode::Char('7'), KeyModifiers::ALT), 1)
            .unwrap();
        assert_eq!(state.text(), "&think high");
        state.key(key(KeyCode::Left), 1).unwrap();
        let before = state.editor.clone();
        state.key(key(KeyCode::F(1)), 1).unwrap();
        state
            .key(
                KeyEvent::new(
                    KeyCode::Char('P'),
                    KeyModifiers::CONTROL | KeyModifiers::SHIFT,
                ),
                1,
            )
            .unwrap();
        assert_eq!(state.editor, before);
        state.category(Category::Agents).unwrap();
        assert_eq!(state.text(), "think high");
        assert!(!is_open_key(&KeyEvent::new(
            KeyCode::Char('p'),
            KeyModifiers::CONTROL
        )));
        assert!(!is_open_key(&KeyEvent::new(
            KeyCode::Char('n'),
            KeyModifiers::CONTROL
        )));
    }

    #[test]
    fn minimal_cancel_restores_nested_view_and_exact_draft_and_caret() {
        let mut draft = Editor::default();
        draft.set("unsent 🐦 draft").unwrap();
        draft.left();
        draft.left();
        let original = draft.clone();
        let mut h = Harness {
            settings: Some(Default::default()),
            ..Default::default()
        };
        h.key(key(KeyCode::F(1)));
        h.query("/model");
        h.menu.as_mut().unwrap().paste("\n界\tfile").unwrap();
        h.key(key(KeyCode::Esc));
        assert!(h.menu.is_none());
        assert!(h.settings.is_some());
        assert!(!h.keymap);
        assert_eq!(draft, original);
        let restored =
            super::super::inline::prompt_editor(draft.text().into(), Some(draft)).unwrap();
        assert_eq!(restored, original);
        let replacement =
            super::super::inline::prompt_editor("replacement".into(), Some(restored)).unwrap();
        assert_eq!(replacement.text(), "replacement");
        assert_eq!(replacement.cursor(), "replacement".len());
        h.key(key(KeyCode::F(1)));
        assert_eq!(h.menu.as_ref().unwrap().text(), "");
        assert_eq!(h.menu.as_ref().unwrap().selected(5), None);
    }

    #[test]
    fn minimal_busy_commands_never_queue_and_current_identity_only_focuses() {
        let mut h = Harness {
            busy: true,
            ..Default::default()
        };
        h.key(key(KeyCode::F(1)));
        h.query("/new");
        assert!(matches!(h.key(key(KeyCode::Enter)), MinimalInput::Handled));
        assert!(h.notice.contains("no command queued"));
        assert_eq!(h.menu.as_ref().unwrap().text(), "/new");
        assert!(matches!(
            h.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            MinimalInput::Pass
        ));
        h.query(">Toggle thinking");
        let before = h.ui.show_thinking;
        assert!(matches!(h.key(key(KeyCode::Enter)), MinimalInput::Handled));
        assert_ne!(h.ui.show_thinking, before);
        h.settings = Some(Default::default());
        h.keymap = true;
        h.key(key(KeyCode::F(1)));
        h.query("&session-17");
        assert!(matches!(h.key(key(KeyCode::Enter)), MinimalInput::Handled));
        assert!(h.menu.is_none());
        assert!(h.settings.is_none());
        assert!(!h.keymap);
        h.busy = false;
        h.key(key(KeyCode::F(1)));
        h.query("/status");
        assert!(
            matches!(h.key(key(KeyCode::Enter)),MinimalInput::Command(command) if command=="/status")
        );
    }

    #[test]
    fn unavailable_categories_have_no_executable_placeholder() {
        for category in [Category::Files, Category::Windows, Category::Terminals] {
            let mut h = Harness::default();
            h.key(key(KeyCode::F(1)));
            h.query(&category.prefix().to_string());
            assert!(minimal_items(&context(), h.menu.as_ref().unwrap().text()).is_empty());
            h.key(key(KeyCode::Down));
            assert!(matches!(h.key(key(KeyCode::Enter)), MinimalInput::Handled));
            assert!(h.menu.is_some());
        }
    }

    #[test]
    fn compact_palette_keeps_active_scope_and_selected_identity_visible() {
        let ui = aw::config::UiConfig {
            theme: aw::config::ThemeMode::Dark,
            ..Default::default()
        };
        let colors = super::super::theme::palette_for(&ui);
        let mut state = State::default();
        state.set("&work").unwrap();
        let mut terminal = Terminal::new(TestBackend::new(72, 21)).unwrap();
        let mut hits = Geometry::default();
        terminal
            .draw(|frame| {
                let area = frame.area();
                hits = draw_minimal(frame, area, &state, &context(), &ui);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let line = |y| (0..72).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        let (x, y) = hits.cursor.unwrap();
        assert!(line(y).contains("› &work"));
        assert_eq!(buffer[(x, y)].bg, colors.editor_background);
        assert_eq!(hits.categories.len(), 7);
        assert!(line(hits.categories[6].0.y).contains("& Agents"));
        let (row, index) = hits.rows[0];
        assert_eq!(index, 0);
        assert!(line(row.y).contains("› work · session-17"));
        assert_eq!(buffer[(row.x, row.y)].bg, colors.selection_background);
        assert!(buffer[(0, 0)].modifier.contains(Modifier::DIM));
        assert!(!buffer[(row.x, row.y)].modifier.contains(Modifier::DIM));
    }

    #[test]
    fn palette_paint_and_hits_stay_inside_owned_viewport_at_all_sizes() {
        let mut state = State::default();
        state.set("界e\u{301}👨‍👩‍👧‍👦").unwrap();
        let rows = (0..30)
            .map(|_| Row {
                category: Category::Files,
                label: "界e\u{301}👨‍👩‍👧‍👦 file",
                description: "bounded",
                shortcut: "",
            })
            .collect::<Vec<_>>();
        state.select(29);
        for (width, height) in [(1, 1), (2, 2), (7, 8), (21, 12), (80, 28), (120, 36)] {
            let mut terminal = Terminal::new(TestBackend::new(width + 4, height + 4)).unwrap();
            let owned = Rect::new(2, 2, width, height);
            let mut geometry = Geometry::default();
            terminal
                .draw(|frame| {
                    geometry = draw(
                        frame,
                        owned,
                        &state,
                        &rows,
                        &Default::default(),
                        "Unavailable",
                        None,
                    )
                })
                .unwrap();
            for (rect, _) in &geometry.rows {
                assert!(owned.contains((rect.x, rect.y).into()));
                assert!(rect.right() <= owned.right());
                assert!(rect.bottom() <= owned.bottom());
            }
            for (rect, category) in &geometry.categories {
                assert!(owned.contains((rect.x, rect.y).into()));
                let text = (rect.x..rect.right())
                    .map(|x| terminal.backend().buffer()[(x, rect.y)].symbol())
                    .collect::<String>();
                assert!(text.contains(category.prefix()));
            }
            if width >= 7 {
                assert_eq!(geometry.categories.len(), 7);
            }
            if height >= 2 {
                assert_eq!(geometry.rows.last().map(|(_, index)| *index), Some(29));
            }
            if let Some((x, y)) = geometry.cursor {
                assert!(owned.contains((x, y).into()));
            }
            for x in 0..width + 4 {
                assert_eq!(terminal.backend().buffer()[(x, 0)].symbol(), " ");
            }
        }
    }
}
