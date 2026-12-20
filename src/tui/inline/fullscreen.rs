//! Alternate-screen Agent. Only an explicit reading gesture moves the bookmark;
//! reflow, composer growth and new output project it into the current frame.
use super::{
    command_palette, extension_lines, owned_transcript_lines, slash_matches, ComposerContext,
    OwnedDrawState, INLINE_KEYMAP_POPUP,
};
use crate::tui::{
    agent_chrome, composer, markdown,
    theme::{palette_for, Palette},
};
use aw::config::UiConfig;
use aw_editor::Editor;
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Paragraph, Scrollbar, ScrollbarState, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

/// Offset in the turn's visible content, not its terminal rows. Soft wraps
/// remove spaces; prompt/code fills and continuation indents add them. Blank
/// rows at the same offset are distinguished so even a one-row page advances.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Passage {
    turn: u64,
    live_tool: usize,
    offset: usize,
    blank: usize,
}

struct Row {
    start: Passage,
    line: Line<'static>,
}

impl Passage {
    fn push(&mut self, rows: &mut Vec<Row>, line: Line<'static>) {
        let count = agent_chrome::passage_units(&line);
        rows.push(Row { start: *self, line });
        self.offset += count;
        self.blank = if count == 0 { self.blank + 1 } else { 0 };
    }

    fn append(&mut self, rows: &mut Vec<Row>, lines: Vec<Line<'static>>) {
        for line in lines {
            self.push(rows, line);
        }
    }
}

#[derive(Default)]
pub(super) struct Reader {
    session: String,
    branch: String,
    anchor: Option<Passage>,
    new_output: bool,
    // Immutable for a read_prompt / stream_turn call at a given width and UI.
    layout: Option<(usize, UiConfig)>,
    rows: Vec<Row>,
    live_start: (usize, Passage),
    live_dirty: bool,
    top: usize,
    visible: Rect,
    jump: Rect,
    modal: bool,
}

impl Reader {
    pub(super) fn begin(&mut self, context: &ComposerContext<'_>) {
        if self.session != context.session || self.branch != context.branch {
            self.session = context.session.into();
            self.branch = context.branch.into();
            self.follow();
        }
        self.layout = None;
        self.visible = Rect::default();
        self.rows.clear();
    }

    pub(super) fn live_changed(&mut self, event: &aw::AgentEvent) {
        if matches!(
            event,
            aw::AgentEvent::Delta { .. }
                | aw::AgentEvent::ToolStarted { .. }
                | aw::AgentEvent::ToolFinished { .. }
        ) {
            // A larger viewport can expose the tail without a scroll gesture.
            // Keep the bookmark across resizes, but follow if output then arrives.
            if self.anchor.is_some() && !self.visible.is_empty() && self.top == self.bottom() {
                self.follow();
            }
            self.live_dirty = true;
            self.new_output |= self.anchor.is_some();
        }
    }

    fn project(&mut self, state: &OwnedDrawState<'_, '_>, width: usize) {
        if self
            .layout
            .as_ref()
            .is_none_or(|(w, ui)| *w != width || ui != state.ui)
        {
            self.rows.clear();
            let mut ui = state.ui.clone();
            ui.output_padding = 0; // Applied once to the viewport, including continuation rows.
            let mut next = Passage::default();
            for turn in state.turns {
                next = Passage {
                    turn: turn.id,
                    ..Default::default()
                };
                if !self.rows.is_empty() {
                    next.push(&mut self.rows, Line::default());
                }
                let lines = owned_transcript_lines(
                    std::slice::from_ref(turn),
                    None,
                    None,
                    &state.context.resources,
                    &ui,
                    width,
                    agent_chrome::HeaderMode::Hidden,
                );
                next.append(&mut self.rows, lines);
            }
            if let Some(prompt) = state.pending_prompt {
                next = Passage {
                    turn: next.turn.saturating_add(1),
                    ..Default::default()
                };
                if !self.rows.is_empty() {
                    next.push(&mut self.rows, Line::default());
                }
                next.append(
                    &mut self.rows,
                    agent_chrome::prompt_lines(prompt, &ui, width),
                );
                next.push(&mut self.rows, Line::default());
            }
            self.live_start = (self.rows.len(), next);
            self.live_dirty = true;
            self.layout = Some((width, state.ui.clone()));
        }
        if self.live_dirty {
            let (start, mut next) = self.live_start;
            self.rows.truncate(start);
            if let Some(live) = state.live {
                let answer = agent_chrome::LiveProjection {
                    answer: &live.answer,
                    tools: &[],
                };
                next.append(
                    &mut self.rows,
                    agent_chrome::live_lines(&answer, state.ui, width),
                );
                // Deltas can extend the answer *above* a tool being read.
                for (index, record) in live.tools.iter().enumerate() {
                    next = Passage {
                        turn: next.turn,
                        live_tool: index + 1,
                        ..Default::default()
                    };
                    if index == 0 && !live.answer.is_empty() {
                        next.push(&mut self.rows, Line::default());
                    }
                    let tool = agent_chrome::LiveProjection {
                        answer: "",
                        tools: std::slice::from_ref(record),
                    };
                    next.append(
                        &mut self.rows,
                        agent_chrome::live_lines(&tool, state.ui, width),
                    );
                }
            }
            self.live_dirty = false;
        }
    }

    fn follow(&mut self) {
        self.anchor = None;
        self.new_output = false;
    }

    fn bottom(&self) -> usize {
        let height = usize::from(self.visible.height);
        let mut end = self.rows.len();
        if height < 3 {
            while end > 0 && self.rows[end - 1].line.width() == 0 {
                end -= 1;
            }
        }
        end.saturating_sub(height)
    }

    pub(super) fn handle(&mut self, event: &Event) -> bool {
        if self.modal || self.visible.is_empty() {
            return false;
        }
        let page = usize::from(self.visible.height).saturating_sub(2).max(1);
        let target = match event {
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                match key.code {
                    KeyCode::PageUp => self.top.saturating_sub(page),
                    KeyCode::PageDown => self.top.saturating_add(page),
                    // End is still the ordinary editor key when already following.
                    KeyCode::End if self.anchor.is_some() => self.bottom(),
                    _ => return false,
                }
            }
            Event::Mouse(mouse) => {
                let at = (mouse.column, mouse.row).into();
                let step = page.min(6);
                match mouse.kind {
                    MouseEventKind::ScrollUp if self.visible.contains(at) => {
                        self.top.saturating_sub(step)
                    }
                    MouseEventKind::ScrollDown if self.visible.contains(at) => {
                        self.top.saturating_add(step)
                    }
                    MouseEventKind::Down(MouseButton::Left) if self.jump.contains(at) => {
                        self.bottom()
                    }
                    _ => return false,
                }
            }
            _ => return false,
        };
        if target >= self.bottom() {
            self.follow();
        } else {
            // A stream event can arrive before the next paint.
            self.top = target;
            self.anchor = Some(self.rows[target].start);
        }
        true
    }

    pub(super) fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        editor: &Editor,
        mut state: OwnedDrawState<'_, '_>,
    ) {
        let area = frame.area();
        let ui = state.ui;
        let p = palette_for(ui);
        frame.render_widget(Block::default().style(p.base_style()), area);
        self.modal =
            state.settings.is_some() || state.show_keymap || state.command_palette.is_some();
        self.jump = Rect::default();
        self.visible = Rect::default();
        if area.is_empty() {
            return;
        }
        let mut body = area;
        let notice_lines = notices(state.notice, inset(area, ui.output_padding).width, p);
        if state.command_palette.is_none() && self.modal {
            let height = (notice_lines.len() as u16).min(area.height - 1);
            frame.render_widget(Paragraph::new(notice_lines), bottom(&mut body, height));
            if let Some(settings) = state.settings.as_mut() {
                settings.draw(frame, body, ui);
            } else {
                let keys = format!("{INLINE_KEYMAP_POPUP}PgUp/PgDown read · End jump to latest");
                frame.render_widget(Paragraph::new(keys).wrap(Wrap { trim: false }), body);
            }
            return;
        }
        let matches = if self.modal {
            Vec::new()
        } else {
            slash_matches(editor.text(), false)
        };
        let popup = matches.len().min(usize::from(ui.autocomplete_max_visible)) as u16;
        let (above, below) = extension_lines(ui, state.context, area.width);
        let mut free = area.height - 1; // Always leave the caret a real cell.
        let mut take = |request: u16| {
            let n = request.min(free);
            free -= n;
            n
        };
        // On a two-row terminal keep the selected completion or a real
        // transcript row, not a separator or a footer.
        let first_match = take(popup.min(1));
        let notice = take(notice_lines.len() as u16);
        if popup == 0 {
            take(1);
        }
        let jump = take(u16::from(popup == 0 && self.anchor.is_some()));
        let activity = take(u16::from(state.live.is_some()));
        let footer = take(below.len().min(8) as u16);
        let custom = take(above.len().min(8) as u16);
        let pad = if area.height >= 7 { take(2) } else { 0 };
        let draft = composer::Draft::new(editor, area, ui, false);
        let edits = 1 + take(draft.rows() - 1);
        let popup = first_match + take(popup.saturating_sub(first_match));
        // The jump link uses the idle gap, so a page down undoes a page up.
        let gap = take(u16::from(area.height >= 10 && jump == 0));
        let footer_area = bottom(&mut body, footer);
        let editor_area = bottom(&mut body, activity + edits + pad);
        bottom(&mut body, gap);
        let popup_area = bottom(&mut body, popup);
        let notice_area = bottom(&mut body, notice);
        let jump_area = bottom(&mut body, jump);
        let above_area = bottom(&mut body, custom);
        self.draw_transcript(frame, body, &state, p);
        frame.render_widget(Paragraph::new(above), above_area);
        frame.render_widget(Paragraph::new(below), footer_area);
        frame.render_widget(
            Paragraph::new(notice_lines),
            inset(notice_area, ui.output_padding),
        );
        if jump > 0 && self.top < self.bottom() {
            let rect = inset(jump_area, ui.output_padding);
            let label = match rect.width {
                0..=9 => "End",
                10..=21 => "End latest",
                35.. if self.new_output && p.plain() => "v New output | End | Jump to latest",
                35.. if self.new_output => "↓ New output · End · Jump to latest",
                _ if p.plain() => "v End | Jump to latest",
                _ => "↓ End · Jump to latest",
            };
            self.jump = Rect {
                width: (label.width() as u16).min(rect.width),
                ..rect
            };
            frame.render_widget(Line::styled(label, p.code), self.jump);
        }
        composer::draw_slash(frame, popup_area, &matches, state.selected, ui, false);
        let options = composer::Options {
            editing: true,
            elapsed: state.live.map(|live| live.elapsed),
            slash: popup != 0,
            recall: state.notice.starts_with("aw:")
                || state
                    .turns
                    .last()
                    .is_some_and(|t| t.outcome != aw::conversation::Outcome::Completed),
            ..Default::default()
        };
        let cursor = composer::draw(frame, editor_area, draft, ui, options);
        if let Some(at) = cursor.filter(|_| !self.modal) {
            frame.set_cursor_position(at);
        }
        if let Some(menu) = state.command_palette {
            let mut overlay = area;
            if notice > 0 {
                overlay.height = notice_area.y.saturating_sub(area.y).max(1);
            }
            command_palette::draw_minimal(frame, overlay, menu, state.context, ui);
        }
    }

    fn draw_transcript(
        &mut self,
        frame: &mut Frame<'_>,
        body: Rect,
        state: &OwnedDrawState<'_, '_>,
        p: Palette,
    ) {
        self.visible = body;
        if body.is_empty() {
            return;
        }
        let text = inset(body, state.ui.output_padding);
        self.project(state, usize::from(text.width));
        if self.rows.is_empty() {
            self.follow();
        }
        let max = self.bottom();
        self.top = self.anchor.map_or(max, |at| {
            self.rows
                .partition_point(|row| row.start <= at)
                .saturating_sub(1)
                .min(max)
        });
        for (rect, row) in text.rows().zip(&self.rows[self.top..]) {
            frame.render_widget(&row.line, rect);
        }
        if max > 0 && self.anchor.is_some() && body.width >= 8 {
            let mut bar = ScrollbarState::new(max + 1)
                .position(self.top)
                .viewport_content_length(usize::from(body.height));
            frame.render_stateful_widget(
                Scrollbar::default()
                    .begin_symbol(None)
                    .end_symbol(None)
                    .track_symbol(Some(if p.plain() { "|" } else { "│" }))
                    .thumb_symbol(if p.plain() { "#" } else { "┃" })
                    .track_style(p.faint)
                    .thumb_style(p.accent),
                body,
                &mut bar,
            );
        }
    }
}

fn bottom(body: &mut Rect, height: u16) -> Rect {
    body.height -= height;
    Rect::new(body.x, body.bottom(), body.width, height)
}

fn inset(mut area: Rect, padding: u8) -> Rect {
    let x = (2 + u16::from(padding)).min(area.width.saturating_sub(4) / 2);
    area.x += x;
    area.width -= 2 * x;
    area
}

fn notices(notice: &str, width: u16, p: Palette) -> Vec<Line<'static>> {
    let style = if notice.starts_with("aw:") {
        p.error_style()
    } else {
        p.text_style()
    };
    aw::presentation::safe_text(notice)
        .lines()
        .flat_map(|line| {
            markdown::wrap_with_prefix(
                Vec::new(),
                vec![Span::styled(line.to_owned(), style)],
                usize::from(width),
                false,
            )
        })
        .take(3)
        .collect()
}
