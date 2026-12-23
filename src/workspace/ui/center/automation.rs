//! Review only the selected rule's state. Inputs and execution stay with the pipeline owner.
use super::*;
use aw_store::{ScheduleOverlapPolicy, ScheduleSummary};

#[derive(Default)]
pub(super) struct Panel {
    painted: Option<Arc<[ScheduleSummary]>>,
    review: Option<Box<ScheduleSummary>>,
    visible: bool,
    saving: bool,
}

impl Panel {
    pub(super) fn reviewing(&self) -> bool {
        self.review.is_some()
    }

    pub(super) fn invalidate(&mut self) {
        self.visible = false;
    }

    fn find(&self, id: &str) -> Option<&ScheduleSummary> {
        self.painted.as_deref()?.iter().find(|rule| rule.id == id)
    }
}

fn interval(seconds: u64) -> String {
    for (factor, unit) in [(86400, "d"), (3600, "h"), (60, "m")] {
        if seconds.is_multiple_of(factor) {
            return format!("{}{unit}", seconds / factor);
        }
    }
    format!("{seconds}s")
}

pub(super) fn cards(s: &Snapshot) -> Vec<Card> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64;
    let mut cards = Vec::new();
    for rule in s.schedules.as_deref().unwrap_or_default() {
        let due = rule.next_due_at.saturating_sub(now);
        let next = if rule.paused {
            "paused".into()
        } else if due <= 0 {
            "due".into()
        } else {
            let seconds = (1 + (due - 1) / 1_000_000) as u64;
            if seconds >= 120 {
                format!("next in {}m", seconds.div_ceil(60))
            } else {
                format!("next in {seconds}s")
            }
        };
        cards.push(Card {
            group: if rule.paused {
                Group::Paused
            } else {
                Group::Upcoming
            },
            title: rule.name.clone(),
            detail: format!(
                "Every {} · {next} · last: {}",
                interval(rule.interval_seconds),
                rule.last_state.as_deref().unwrap_or("no runs")
            ),
            target: Destination::Rule(rule.id.clone()),
        });
    }
    cards.sort_by_key(|c| c.group);
    cards
}

fn cadence(rule: &ScheduleSummary) -> String {
    let overlap = match rule.overlap_policy {
        ScheduleOverlapPolicy::Serial => "Wait for prior run",
        ScheduleOverlapPolicy::Skip => "Skip overlaps",
    };
    format!("Every {} · {overlap}", interval(rule.interval_seconds))
}

fn current(s: &Snapshot, rule: &ScheduleSummary) -> bool {
    s.store_id.is_some()
        && s.schedules
            .as_deref()
            .is_some_and(|items| items.contains(rule))
}

impl Center {
    fn selected_rule(&self) -> Option<&ScheduleSummary> {
        let Destination::Rule(id) = &self.cards.get(self.selected)?.target else {
            return None;
        };
        self.automation.find(id)
    }

    pub(super) fn rule_help(&self, width: u16) -> &'static str {
        match (self.selected_rule().is_some_and(|r| r.paused), width < 65) {
            (true, true) => "Enter Resume…   Esc Back   F5 Refresh",
            (false, true) => "Enter Pause…   Esc Back   F5 Refresh",
            (true, false) => "Enter Resume…   ↑ ↓ Select   ← → History   F5 Refresh   Esc Back",
            (false, false) => "Enter Pause…   ↑ ↓ Select   ← → History   F5 Refresh   Esc Back",
        }
    }

    pub(super) fn rule_details(&self, frame: &mut Frame<'_>, body: &mut Rect, p: Palette) {
        let Some(rule) = self.selected_rule() else {
            return;
        };
        body.height -= 6;
        let mut details = Rect::new(body.x, body.bottom() + 1, body.width, 5);
        frame.render_widget(
            Paragraph::new(caption(&rule.name, details.width)).style(p.markdown_strong_style()),
            take_rows(&mut details, 1),
        );
        for (label, value) in [
            ("When", cadence(rule)),
            ("Then", format!("Run pipeline {}", rule.pipeline)),
            ("Binding", rule.binding.clone()),
            (
                "Last run",
                rule.last_state
                    .clone()
                    .unwrap_or_else(|| "No occurrences".into()),
            ),
        ] {
            frame.render_widget(
                Paragraph::new(caption(&format!("{label:10}{value}"), details.width))
                    .style(p.text_style()),
                take_rows(&mut details, 1),
            );
        }
    }

    pub(super) fn review_rule(&mut self, s: &Snapshot, id: &str) {
        if s.busy || s.state_pending || self.automation.saving {
            self.notice = Some("Workspace busy · try again when idle".into());
            return;
        }
        let Some(rule) = self.automation.find(id).filter(|rule| current(s, rule)) else {
            self.notice = Some("Rule changed · F5 to refresh".into());
            return;
        };
        self.automation.review = Some(Box::new(rule.clone()));
        self.notice = None;
        self.invalidate_hits();
    }

    pub(super) fn draw_review(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        s: &Snapshot,
        p: Palette,
    ) -> bool {
        self.invalidate_hits();
        if self.automation.saving {
            self.notice = Some(if s.state_pending {
                "Saving schedule…".into()
            } else {
                self.automation.saving = false;
                s.status.clone()
            });
        }
        // Preserve the exact inventory behind the displayed cards for the next input.
        self.automation.painted = s.schedules.clone();
        let Some(rule) = self.automation.review.as_deref() else {
            return false;
        };
        if !current(s, rule) {
            self.automation.review = None;
            self.notice = Some("Rule changed · review the refreshed schedule".into());
            return false;
        }
        let (title, action, effect) = if rule.paused {
            ("Resume schedule?", "Y  Resume", format!(
                "Keep the next deadline. If missed, wait {} from resume.\nAn earlier claim may still run.", interval(rule.interval_seconds)))
        } else {
            (
                "Pause schedule?",
                "Y  Pause",
                "Stop new admissions for this rule.\nAlready admitted work continues.".to_owned(),
            )
        };
        let width = area.width.saturating_sub(4).min(76);
        let info = format!("{}\nLocal · {} · generation {}\n\nRule      {}\nPipeline  {}\nBinding   {}\n{}\n\n{effect}\nExecution requires aw schedule run-due.",
            rule.name, s.actor, rule.generation, rule.id, rule.pipeline, rule.binding, cadence(rule));
        let lines = wrap(&info, width.max(1));
        let height = lines.len() as u16 + 3;
        if width < 30 || height > area.height {
            frame.render_widget(
                Paragraph::new("Enlarge to review · Esc cancels").style(p.text_style()),
                area,
            );
            return true;
        }
        let mut body = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        frame.render_widget(
            Paragraph::new(title).style(p.markdown_strong_style().fg(p.warning)),
            take_rows(&mut body, 1),
        );
        frame.render_widget(
            Paragraph::new(lines.join("\n")).style(p.text_style()),
            take_rows(&mut body, lines.len() as u16),
        );
        take_rows(&mut body, 1);
        self.button(frame, &mut body, action, Link::RuleAction(true), p);
        body.width -= 4;
        self.button(frame, &mut body, "Esc  Cancel", Link::RuleAction(false), p);
        self.automation.visible = true;
        true
    }
}

impl Ui {
    pub(super) fn finish_rule_review(&mut self, worker: &Worker, apply: bool) {
        if apply && !self.center.automation.visible {
            return;
        }
        let Some(expected) = self.center.automation.review.take() else {
            return;
        };
        self.center.invalidate_hits();
        if !apply {
            return;
        }
        if !current(&self.snapshot, &expected) {
            self.center.notice = Some("Rule changed · F5 to refresh".into());
            return;
        }
        let paused = !expected.paused;
        if self.owner(
            worker,
            Command::SetSchedulePaused { expected, paused },
            false,
        ) {
            self.center.automation.saving = true;
        } else {
            self.center.notice = Some(self.notice.clone());
        }
    }
}
