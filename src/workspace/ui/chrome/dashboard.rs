//! Dashboard presets borrow the active group's views. No extra tabs, owner
//! requests or saved layout state are needed to inspect a conversation.
use super::*;
use crate::tui::agent_chrome::factual_tool_status;
use crate::workspace::tab_strip;
use aw::presentation::{tool_label, tool_tone, ToolTone};

impl Ui {
    pub(super) fn dashboard_switch(
        &mut self,
        frame: &mut Frame<'_>,
        group: Id,
        area: Rect,
        review: bool,
    ) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let choices = [
            (Control::Dashboard(group), "Overview".into()),
            (Control::Review(group), "Code review".into()),
        ];
        let active = choices[usize::from(review)].0;
        let row = inset(area, 2);
        let (hits, _) = tab_strip::mini(frame, row, &choices, active, palette);
        for (rect, control) in hits {
            if control != active {
                self.hit(rect, Hit::Control(control));
            }
        }
    }

    fn dashboard_progress(&mut self, frame: &mut Frame<'_>, panel: &mut Rect, wide: bool) {
        let Some(report) = self.session_report() else {
            self.link(
                frame,
                take_rows(panel, 1),
                "Summary & to-dos…",
                Control::Progress,
            );
            return;
        };
        if panel.height < 3 {
            let meter = report.meter(panel.width);
            self.link(frame, take_rows(panel, 1), &meter, Control::Progress);
            return;
        }
        let p = crate::tui::theme::palette_for(&self.ui_config);
        let start = panel.y;
        let title = format!("Summary · Turn {} ›", self.snapshot.turns[report.index].id);
        frame.render_widget(
            Paragraph::new(caption(&title, panel.width)).style(Style::default().fg(p.accent)),
            take_rows(panel, 1),
        );
        let rows = if wide && panel.height >= 10 { 3 } else { 1 };
        let text = caption(&report.summary, panel.width.saturating_mul(rows));
        for line in wrap(&text, panel.width).into_iter().take(usize::from(rows)) {
            frame.render_widget(
                Paragraph::new(line).style(p.text_style()),
                take_rows(panel, 1),
            );
        }
        frame.render_widget(
            Paragraph::new(report.meter(panel.width)).style(p.text_style()),
            take_rows(panel, 1),
        );
        if wide {
            let count = usize::from(panel.height.saturating_sub(6)).min(8);
            for (done, label) in report.tasks.iter().take(count) {
                let (mark, color) = if *done {
                    ("✓", p.success)
                } else {
                    ("○", p.muted)
                };
                let line = Line::from(vec![
                    Span::styled(format!("{mark} "), Style::default().fg(color)),
                    Span::styled(
                        caption(label, panel.width.saturating_sub(2)),
                        p.text_style(),
                    ),
                ]);
                frame.render_widget(Paragraph::new(line), take_rows(panel, 1));
            }
        }
        self.hit(
            Rect::new(panel.x, start, panel.width, panel.y - start),
            Hit::Control(Control::Progress),
        );
    }

    pub(super) fn draw_overview(&mut self, frame: &mut Frame<'_>, body: &mut Rect) {
        if body.height < 10 || body.width < 24 {
            return;
        }
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let heading = palette.text_style().add_modifier(Modifier::BOLD);
        let quiet = Style::default().fg(palette.muted);
        let wide = body.width >= 84 && body.height >= 16;
        let stacked = !wide && body.height >= 14 && self.session_report().is_some();
        let mut panel = if wide {
            let width = (body.width / 3).clamp(32, 46);
            body.width -= width;
            let rail = Rect {
                x: body.right(),
                width,
                ..*body
            };
            frame.render_widget(
                Block::default()
                    .borders(Borders::LEFT)
                    .border_style(Style::default().fg(palette.faint)),
                rail,
            );
            let mut content = inset(rail, 2);
            take_rows(&mut content, 1);
            content
        } else {
            inset(take_rows(body, if stacked { 6 } else { 3 }), 2)
        };
        let s = &self.snapshot;
        let latest = s.turns.last();
        let (state, color) = if s.needs_inspection {
            ("Inspection required".into(), palette.warning)
        } else if s.busy {
            (self.foreground_status(), palette.accent)
        } else if s.state_pending {
            ("Saving".into(), palette.warning)
        } else if let Some(turn) = latest {
            (
                format!("Turn {} · {:?}", turn.id, turn.outcome),
                palette.foreground,
            )
        } else {
            ("No turns yet".into(), palette.muted)
        };
        let status = take_rows(&mut panel, 1);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Now   ", heading),
                Span::styled(
                    caption(&state, status.width.saturating_sub(6)),
                    Style::default().fg(color),
                ),
            ])),
            status,
        );
        let live = !s.pending_prompt.is_empty() || !s.live_tools.is_empty();
        let records = if live {
            s.live_tools.as_slice()
        } else {
            latest.map_or(&[][..], |turn| turn.tool_records.as_slice())
        };
        let mut ok = 0;
        let mut problems = 0;
        for record in records {
            match tool_tone(Some(record)) {
                ToolTone::Success => ok += 1,
                ToolTone::Failure => problems += 1,
                ToolTone::Neutral => (),
            }
        }
        let mut summary = if records.is_empty() {
            "No tool calls".to_owned()
        } else {
            format!("{ok} succeeded")
        };
        if problems > 0 {
            summary.push_str(&format!(
                " · {problems} issue{}",
                if problems == 1 { "" } else { "s" }
            ));
        }
        if records.len() > ok + problems {
            summary.push_str(&format!(" · {} pending", records.len() - ok - problems));
        }
        if wide {
            take_rows(&mut panel, 1);
            let label = if live {
                "Current tools"
            } else if latest.is_some() {
                "Last turn · tools"
            } else {
                "Tools"
            };
            frame.render_widget(
                Paragraph::new(label).style(heading),
                take_rows(&mut panel, 1),
            );
        } else {
            summary.insert_str(0, "Tools   ");
        }
        let tools = take_rows(&mut panel, 1);
        frame.render_widget(
            Paragraph::new(caption(&summary, tools.width)).style(quiet),
            tools,
        );
        if wide {
            for record in records.iter().rev().take(4) {
                let row = take_rows(&mut panel, 1);
                let color = match tool_tone(Some(record)) {
                    ToolTone::Success => palette.success,
                    ToolTone::Failure => palette.warning,
                    ToolTone::Neutral => palette.accent,
                };
                let line = Line::from(vec![
                    Span::styled(
                        format!("{:<13}", factual_tool_status(record)),
                        Style::default().fg(color),
                    ),
                    Span::styled(
                        caption(&tool_label(record), row.width.saturating_sub(13)),
                        palette.text_style(),
                    ),
                ]);
                frame.render_widget(Paragraph::new(line), row);
            }
        }
        self.hit(status, Hit::Control(Control::Now));
        self.hit(
            Rect {
                y: status.bottom(),
                height: panel.y - status.bottom(),
                ..status
            },
            Hit::Control(Control::Activity),
        );
        if wide {
            take_rows(&mut panel, 1);
        }
        self.dashboard_progress(frame, &mut panel, wide);
        if !wide {
            return;
        }
        take_rows(&mut panel, 1);
        frame.render_widget(
            Paragraph::new("Workspace").style(heading),
            take_rows(&mut panel, 1),
        );
        for (label, control) in [
            ("Browse files", Control::Navigator(Navigator::Files)),
            ("Inspect Git changes", Control::Navigator(Navigator::Git)),
            ("Terminals…", Control::Terminals),
            ("Connections…", Control::Connect),
        ] {
            self.link(frame, take_rows(&mut panel, 1), label, control);
        }
    }
}
