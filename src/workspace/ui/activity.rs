//! Activity links are local to the displayed transcript, not writer switches.
use super::*;
use aw::conversation::{Outcome, Turn};
use aw_agent_core::{ToolRecord, ToolStatus};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Problems,
    Progress,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Link {
    Problems,
    Progress,
    Turn(usize),
}

#[derive(Default)]
pub(super) struct History {
    filter: Filter,
    selected: Option<Selection>,
}

struct Selection {
    tab: Id,
    // Position in this exact immutable projection, never a display label.
    turn: usize,
    history: std::sync::Weak<Vec<Turn>>,
    destination: Option<Id>,
    pending: bool,
}

#[derive(Default)]
pub(super) struct Rows {
    pub lines: Vec<String>,
    pub turns: Vec<(usize, usize)>,
}

fn problem(tool: &ToolRecord) -> bool {
    matches!(
        tool.status,
        ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Interrupted
    ) || tool.output.as_ref().is_some_and(|output| output.is_error)
}

impl Rows {
    fn tools(&mut self, tools: &[ToolRecord], problems: bool) {
        for record in tools.iter().filter(|record| !problems || problem(record)) {
            self.lines.push(format!(
                "  {:<13}{}  ·  {}",
                crate::tui::agent_chrome::factual_tool_status(record),
                chrome::caption(&aw::presentation::tool_label(record), 64),
                chrome::caption(&record.execution_site, 64),
            ));
        }
    }
}

impl Ui {
    pub(super) fn foreground_status(&self) -> String {
        let mut running = self
            .snapshot
            .live_tools
            .iter()
            .filter(|record| record.status == ToolStatus::Running);
        match (running.next(), running.next()) {
            (None, _) => "Working".into(),
            (Some(tool), None) => format!(
                "Running {} · {}",
                aw::presentation::tool_label(tool),
                aw_editor::display(&tool.execution_site)
            ),
            _ => format!("{} tool calls running", running.count() + 2),
        }
    }

    pub(super) fn activity_rows(&self, width: u16) -> Rows {
        let s = &self.snapshot;
        let mut result = Rows::default();
        if self.activity.filter == Filter::Progress {
            if let Some(report) = self.session_report() {
                result.turns.push((0, report.index));
                result.lines.push(format!(
                    "  Turn {} · Agent report",
                    s.turns[report.index].id
                ));
                result.lines.push(String::new());
                result.lines.push("Summary".into());
                result.lines.extend(wrap(&report.summary, width));
                result.lines.push(String::new());
                result.lines.push(report.meter(width));
                for (done, label) in &report.tasks {
                    let mark = if *done { "[x]" } else { "[ ]" };
                    result.lines.extend(wrap(&format!("{mark} {label}"), width));
                }
            } else {
                result.lines.extend(wrap(
                    "No recent Agent report. Ask the Agent to end its reply with a ## Summary heading and short paragraph, then ## Todo and a flat checklist:\n\n- [x] Finished task\n- [ ] Next task\n\nF1 → Draft progress request inserts an editable example in an empty composer. Only completed replies count.",
                    width,
                ));
            }
            return result;
        }
        let problems = self.activity.filter == Filter::Problems;
        let mut remaining = 128;
        let mut history = Vec::new();
        for (index, turn) in s.turns.iter().enumerate().rev().take(64) {
            if remaining == 0 {
                break;
            }
            let skip = turn.tool_records.len().saturating_sub(remaining);
            let tools = &turn.tool_records[skip..];
            remaining -= tools.len();
            history.push((index, turn, tools));
        }
        if history.len() < s.turns.len()
            || history
                .last()
                .is_some_and(|(_, turn, tools)| tools.len() < turn.tool_records.len())
        {
            result
                .lines
                .push("Earlier history omitted · see Conversation".into());
        }
        for (index, turn, tools) in history.into_iter().rev() {
            if problems
                && turn.outcome == Outcome::Completed
                && !turn.needs_reconciliation
                && !tools.iter().any(problem)
            {
                continue;
            }
            result.turns.push((result.lines.len(), index));
            let outcome = if turn.needs_reconciliation {
                "Needs inspection".into()
            } else {
                format!("{:?}", turn.outcome)
            };
            let label = format!("  Turn {} · {outcome}", turn.id);
            let available = width.saturating_sub(label.width() as u16 + 5);
            result.lines.push(if available >= 8 {
                format!("{label} · {}", chrome::caption(&turn.prompt, available))
            } else {
                label
            });
            result.tools(tools, problems);
        }
        if problems && result.turns.is_empty() {
            result
                .lines
                .push("No problems in recent turns · f Show all".into());
        }
        if !problems {
            if !s.activity.is_empty() {
                result.lines.push("Recent events".into());
                result
                    .lines
                    .extend(s.activity.iter().map(|line| chrome::caption(line, 256)));
            }
            if let Some(rail) = &s.event_rail {
                for notice in rail.notices() {
                    let text: String = notice
                        .lines
                        .iter()
                        .flat_map(|row| &row.spans)
                        .map(|span| aw::presentation::safe_text(&span.text))
                        .collect();
                    if !text.is_empty() {
                        result
                            .lines
                            .extend(wrap(&format!("• {text}"), width.max(1)));
                    }
                }
            }
        }
        if s.needs_inspection || s.busy || !s.live_tools.is_empty() {
            let status = if s.needs_inspection {
                "Needs inspection".into()
            } else if s.busy {
                self.foreground_status()
            } else {
                "Latest tools".into()
            };
            result
                .lines
                .push(chrome::caption(&format!("Now · {status}"), width));
            result.tools(
                &s.live_tools[s.live_tools.len().saturating_sub(16)..],
                false,
            );
        }
        if result.lines.is_empty() {
            result
                .lines
                .push("No activity yet. Turns and tool results will appear here.".into());
        }
        result
    }

    fn selection(&self) -> Option<&Selection> {
        self.activity.selected.as_ref().filter(|link| {
            link.history.ptr_eq(&Arc::downgrade(&self.snapshot.turns))
                && self
                    .layout
                    .tabs
                    .get(&link.tab)
                    .is_some_and(|tab| tab.target == Target::Activity)
        })
    }

    pub(super) fn selected_activity_turn(&self, tab: Id) -> Option<usize> {
        self.selection()
            .filter(|link| link.tab == tab)
            .map(|link| link.turn)
    }

    pub(super) fn activity_bar(&mut self, frame: &mut Frame<'_>, tab: Id, area: &mut Rect) {
        if area.height < 3 {
            return;
        }
        let bar = chrome::take_rows(area, 1);
        let filter = match self.activity.filter {
            Filter::Problems => "Problems · f All",
            Filter::All => "All · f Problems",
            Filter::Progress => "Progress · f Problems",
        };
        let progress = if self.activity.filter == Filter::Progress {
            "p All"
        } else {
            "p Progress"
        };
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        frame.render_widget(
            Paragraph::new(format!(
                "{filter}   {progress}   ↑↓ Select   Enter Open turn"
            ))
            .style(Style::default().fg(palette.muted)),
            bar,
        );
        if area.height >= 6 && !self.showing_progress() {
            frame.render_widget(
                Paragraph::new("Turn activity · background jobs and waits not shown")
                    .style(Style::default().fg(palette.muted)),
                chrome::take_rows(area, 1),
            );
        }
        let mut x = bar.x;
        for (label, link) in [(filter, Link::Problems), (progress, Link::Progress)] {
            if x >= bar.right() {
                break;
            }
            let width = (bar.right() - x).min(label.width() as u16);
            self.hit(
                Rect::new(x, bar.y, width, 1),
                Hit::Activity {
                    tab,
                    link,
                    generation: self.snapshot.generation,
                },
            );
            x += width + 3;
        }
    }

    fn select_activity(&mut self, tab: Id, turn: usize) {
        self.activity.selected = Some(Selection {
            tab,
            turn,
            history: Arc::downgrade(&self.snapshot.turns),
            destination: None,
            pending: false,
        });
    }

    pub(super) fn showing_progress(&self) -> bool {
        self.activity.filter == Filter::Progress
    }

    pub(super) fn show_activity(&mut self, progress: bool) {
        if progress {
            self.set_activity_filter(Filter::Progress);
        } else if self.activity.filter == Filter::Progress {
            self.set_activity_filter(Filter::All);
        }
        self.open(Target::Activity);
    }

    fn toggle_problems(&mut self) {
        self.set_activity_filter(if self.activity.filter == Filter::Problems {
            Filter::All
        } else {
            Filter::Problems
        });
    }

    fn set_activity_filter(&mut self, filter: Filter) {
        if self.activity.filter == filter {
            return;
        }
        self.activity.filter = filter;
        self.activity.selected = None;
        self.rendered
            .retain(|_, view| view.target != Target::Activity);
        for tab in self
            .layout
            .tabs
            .values()
            .filter(|tab| tab.target == Target::Activity)
        {
            self.scroll.remove(&tab.id);
            self.reading.remove(&tab.id);
            self.find.remove(&tab.id);
        }
    }

    pub(super) fn activity_click(&mut self, tab: Id, link: Link, generation: u64) {
        let Some(group) = self.layout.group_for(tab) else {
            return;
        };
        if self.snapshot.generation != generation
            || !self
                .layout
                .active(group)
                .is_some_and(|active| active.id == tab && active.target == Target::Activity)
        {
            return;
        }
        self.apply(Action::Focus(group));
        match link {
            Link::Turn(turn) => {
                self.select_activity(tab, turn);
                self.open_activity_turn(tab);
            }
            Link::Progress => self.toggle_progress(),
            Link::Problems => self.toggle_problems(),
        }
    }

    fn toggle_progress(&mut self) {
        self.set_activity_filter(if self.showing_progress() {
            Filter::All
        } else {
            Filter::Progress
        });
    }

    pub(super) fn activity_key(&mut self, key: KeyEvent) -> bool {
        let Some(tab) = self.layout.active(self.layout.focused) else {
            return false;
        };
        if tab.target != Target::Activity || !key.modifiers.is_empty() {
            return false;
        }
        let tab = tab.id;
        match key.code {
            KeyCode::Char('f') => self.toggle_problems(),
            KeyCode::Char('p') => self.toggle_progress(),
            KeyCode::Enter => self.open_activity_turn(tab),
            KeyCode::Up | KeyCode::Down => {
                let Some(view) = self
                    .rendered
                    .get(&tab)
                    .filter(|v| v.revision == self.snapshot.generation)
                else {
                    return false;
                };
                let turns = &view.activity_turns;
                if turns.is_empty() {
                    return false;
                }
                let current = self
                    .selected_activity_turn(tab)
                    .and_then(|id| turns.iter().position(|(_, turn)| *turn == id));
                let index = if key.code == KeyCode::Up {
                    current.unwrap_or(turns.len()).saturating_sub(1)
                } else {
                    current.map_or(0, |n| (n + 1).min(turns.len() - 1))
                };
                let (row, turn) = turns[index];
                self.select_activity(tab, turn);
                self.scroll
                    .entry(tab)
                    .or_default()
                    .jump_to(row, SCROLLOFF_ROWS);
            }
            _ => return false,
        }
        true
    }

    fn open_activity_turn(&mut self, tab: Id) {
        if self.selected_activity_turn(tab).is_none() {
            self.notice = "Select a recent turn with ↑ or ↓".into();
            return;
        }
        self.chrome.leave_dashboard(self.group());
        self.open(Target::Conversation);
        let Some(destination) = self
            .layout
            .active(self.layout.focused)
            .filter(|t| t.target == Target::Conversation)
        else {
            return;
        };
        self.input = false;
        let link = self.activity.selected.as_mut().expect("selected turn");
        link.destination = Some(destination.id);
        link.pending = true;
        self.notice.clear();
    }

    pub(super) fn activity_anchor(&mut self, tab: Id, starts: &[usize]) -> Option<usize> {
        let link = self
            .selection()
            .filter(|link| link.pending && link.destination == Some(tab))?;
        let index = link.turn;
        self.activity.selected.as_mut()?.pending = false;
        starts.get(index).copied()
    }

    pub(super) fn activity_return(&self) -> Option<(Id, u64)> {
        let link = self.selection()?;
        let tab = self.layout.active(self.layout.focused)?;
        (!self.input && link.destination == Some(tab.id) && tab.target == Target::Conversation)
            .then_some((link.tab, self.snapshot.turns.get(link.turn)?.id))
    }

    pub(super) fn reconcile_activity_link(&mut self) {
        if self.activity_return().is_none() {
            if let Some(link) = &mut self.activity.selected {
                link.destination = None;
                link.pending = false;
            }
        }
    }

    pub(super) fn back_to_activity(&mut self) -> bool {
        let Some((tab, _)) = self.activity_return() else {
            return false;
        };
        let Some(group) = self.layout.group_for(tab) else {
            return false;
        };
        self.apply(Action::Select { group, tab });
        true
    }
}
