//! Read-only progress from an Agent's public answer, never tool or execution state.
use super::*;
use crate::tui::markdown::{checkbox, fence};
use aw::conversation::{Outcome, Turn};

pub(super) struct Report {
    pub index: usize,
    pub summary: String,
    pub tasks: Vec<(bool, String)>,
    pub done: usize,
}

impl Report {
    pub(super) fn latest(turns: &[Turn]) -> Option<Self> {
        let mut budget = 256 * 1024usize;
        for (index, turn) in turns.iter().enumerate().rev().take(64) {
            if turn.outcome != Outcome::Completed || turn.needs_reconciliation {
                continue;
            }
            budget = budget.checked_sub(turn.answer.len())?;
            if let Some(report) = Self::from_answer(index, &turn.answer) {
                return Some(report);
            }
        }
        None
    }

    // Require a whole pair of Markdown sections at the end of one reply.
    // Don't combine partial lists across turns or count examples inside fences.
    fn from_answer(index: usize, answer: &str) -> Option<Self> {
        if !answer.contains("## ") {
            return None;
        }
        let mut code = None;
        let mut summary = None;
        let mut todo = false;
        let mut tasks = Vec::new();
        for line in answer.lines().map(str::trim_end).filter(|s| !s.is_empty()) {
            if let Some((marker, length)) = code {
                if fence(line)
                    .is_some_and(|(c, n, rest)| c == marker && n >= length && rest.is_empty())
                {
                    code = None;
                }
                continue;
            }
            if let Some((marker, length, _)) = fence(line) {
                code = Some((marker, length));
                summary = None;
            } else if line.eq_ignore_ascii_case("## Summary") {
                summary = Some(String::new());
                todo = false;
                tasks.clear();
            } else if let Some(text) = &mut summary {
                if todo {
                    let task = line
                        .strip_prefix(['-', '*', '+'])
                        .and_then(|s| s.strip_prefix(' '))
                        .and_then(checkbox);
                    if let Some((done, label)) =
                        task.filter(|(_, s)| !s.trim().is_empty() && tasks.len() < 128)
                    {
                        tasks.push((done, chrome::caption(label.trim(), 256)));
                    } else {
                        summary = None;
                    }
                } else if line.eq_ignore_ascii_case("## Todo")
                    || line.eq_ignore_ascii_case("## To-do")
                {
                    todo = true;
                } else if line.starts_with(['#', '>', ' ', '\t']) {
                    summary = None;
                } else {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(line);
                }
            }
        }
        let summary = summary.filter(|s| !s.is_empty() && !tasks.is_empty())?;
        let done = tasks.iter().filter(|(done, _)| *done).count();
        Some(Self {
            index,
            summary: chrome::caption(&summary, 1024),
            tasks,
            done,
        })
    }

    pub fn meter(&self, width: u16) -> String {
        let total = self.tasks.len();
        let label = format!("To-do  {}/{total} done", self.done);
        let cells = usize::from(width).saturating_sub(label.width() + 2).min(24);
        if cells < 4 {
            return label;
        }
        let filled = self.done * cells / total;
        format!(
            "{label}  {}{}",
            "█".repeat(filled),
            "─".repeat(cells - filled)
        )
    }
}

impl Ui {
    pub(super) fn session_report(&self) -> Option<&Report> {
        self.report
            .get_or_init(|| Report::latest(&self.snapshot.turns))
            .as_ref()
    }
}
