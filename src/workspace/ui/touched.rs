//! Touched is a transient filter over one launch reader, not a filesystem scan.
use super::*;
use aw::file_activity::{Activity, Touch};

#[derive(Default)]
pub(super) struct Cursor {
    pub active: bool,
    selected: usize,
    filter: String,
}

impl NavState {
    pub(super) fn selection(&mut self) -> &mut usize {
        if self.touched.active {
            &mut self.touched.selected
        } else {
            &mut self.selected
        }
    }

    pub(super) fn query(&self) -> &str {
        if self.touched.active {
            &self.touched.filter
        } else {
            &self.filter
        }
    }

    pub(super) fn set_query(&mut self, query: String) {
        if self.touched.active {
            self.touched.filter = query;
        } else {
            self.filter = query;
        }
        *self.selection() = 0;
    }
}

fn visible<'a>(snapshot: &'a Snapshot, access: &Access) -> Option<&'a Activity> {
    #[cfg(target_os = "linux")]
    return snapshot.file_activity.as_ref()?.visible(snapshot, access);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (snapshot, access);
        None
    }
}

fn label(path: &str) -> &str {
    if path.is_empty() {
        "."
    } else {
        path
    }
}

impl Cursor {
    fn reconcile(&mut self, before: Option<&Activity>, after: Option<&Activity>) {
        let selected = before.and_then(|a| self.rows(a).nth(self.selected));
        self.selected = selected
            .and_then(|(path, _)| self.rows(after?).position(|(p, _)| p == path))
            .unwrap_or_default();
    }

    fn rows<'a>(&self, activity: &'a Activity) -> impl Iterator<Item = (&'a str, &'a Touch)> {
        let query = self.filter.trim().to_lowercase();
        activity.paths().filter_map(move |(path, timeline)| {
            if !query.is_empty() && !label(path).to_lowercase().contains(&query) {
                return None;
            }
            Some((path, &timeline.events.back()?.touch))
        })
    }
}

impl Ui {
    pub(super) fn launch_activity(&self) -> Option<&Activity> {
        visible(
            &self.snapshot,
            &self.file_scopes.access(&ScopeId::launch())?,
        )
    }

    // Keep the selected path across new observations, without caching names
    // past the reader's lifetime. An old mouse row must not open a new path.
    pub(super) fn update_touched(&mut self, next: &Snapshot) {
        let Some(access) = self.file_scopes.access(&ScopeId::launch()) else {
            return;
        };
        let before = visible(&self.snapshot, &access);
        let after = visible(next, &access);
        match (before, after) {
            (None, None) => return,
            (Some(a), Some(b)) if std::ptr::eq(a, b) => return,
            _ => {}
        }
        for (&(pane, kind), state) in &mut self.nav {
            if kind != Navigator::Files
                || self.layout.files_scope_for(pane) != Some(&ScopeId::launch())
            {
                continue;
            }
            state.touched.reconcile(before, after);
            if state.touched.active {
                self.hit_regions.retain(|region| {
                    !matches!(region.hit, Hit::NavigatorRow {
                    pane: id, kind: Navigator::Files, ..
                } if id == pane)
                });
            }
        }
    }

    pub(super) fn toggle_touched(&mut self, pane: Id) {
        if !cfg!(target_os = "linux")
            || self.layout.files_scope_for(pane) != Some(&ScopeId::launch())
        {
            return;
        }
        if !matches!(
            self.layout.panes.get(&pane),
            Some(Pane::Navigator {
                kind: Navigator::Files
            })
        ) {
            return;
        }
        self.apply(Action::Focus(pane));
        self.input = false;
        let active = self
            .nav
            .entry((pane, Navigator::Files))
            .or_default()
            .touched
            .active;
        self.set_touched(pane, !active);
    }

    pub(super) fn set_touched(&mut self, pane: Id, active: bool) {
        // A click can change the list while its filter editor is still open.
        if matches!(self.search.as_ref().map(|s| &s.target),
            Some(SearchTarget::Navigator { pane: id, kind: Navigator::Files }) if *id == pane)
        {
            self.search = None;
        }
        self.nav
            .entry((pane, Navigator::Files))
            .or_default()
            .touched
            .active = active;
        self.hit_regions.retain(|region| {
            !matches!(region.hit,
            Hit::NavigatorRow { pane: id, kind: Navigator::Files, .. }
            | Hit::NavigatorDisplay { pane: id, kind: Navigator::Files, .. }
            | Hit::Control(Control::Touched(id)) if id == pane)
        });
    }

    pub(super) fn open_touched(&mut self, browser: &Browser, pane: Id) {
        if self.layout.files_scope_for(pane) != Some(&ScopeId::launch()) {
            return;
        }
        let cursor = &self.nav[&(pane, Navigator::Files)].touched;
        let Some((path, touch)) = self
            .launch_activity()
            .and_then(|a| cursor.rows(a).nth(cursor.selected))
        else {
            return;
        };
        let path = path.to_owned();
        if touch.operation == "ls" {
            // An explicit directory open, not evidence about any children.
            self.set_touched(pane, false);
            self.search_file_filter(browser, pane, "");
            let state = self.nav.get_mut(&(pane, Navigator::Files)).unwrap();
            state.set_query(String::new());
            state.display = NavDisplay::List;
            self.list_files(browser, pane, path);
        } else {
            self.preview_file(browser, pane, path);
        }
    }

    pub(super) fn draw_touched(&mut self, frame: &mut Frame<'_>, pane: Id, mut area: Rect) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let muted = Style::default().fg(palette.muted);
        self.link(
            frame,
            chrome::take_rows(&mut area, 1),
            "Touched · f All files",
            Control::Touched(pane),
        );
        let cursor = &self.nav[&(pane, Navigator::Files)].touched;
        let Some(activity) = self
            .launch_activity()
            .filter(|_| self.layout.files_scope_for(pane) == Some(&ScopeId::launch()))
        else {
            frame.render_widget(Paragraph::new("History unavailable").style(muted), area);
            return;
        };
        let incomplete = activity.incomplete || activity.paths().any(|(_, t)| t.omitted);
        let note = if incomplete {
            "Partial · some omitted"
        } else {
            "Local prompts · no shell"
        };
        frame.render_widget(
            Paragraph::new(note).style(muted),
            chrome::take_rows(&mut area, 1),
        );
        if !cursor.filter.is_empty() {
            frame.render_widget(
                Paragraph::new(format!("filter: {}", aw_editor::display(&cursor.filter)))
                    .style(muted),
                chrome::take_rows(&mut area, 1),
            );
        }
        let rows: Vec<_> = cursor.rows(activity).collect();
        if rows.is_empty() {
            let msg = if !cursor.filter.is_empty() {
                "No matches"
            } else {
                "No observed paths"
            };
            frame.render_widget(Paragraph::new(msg).style(muted), area);
            return;
        }
        let selected = cursor.selected.min(rows.len() - 1);
        let count = rows.len();
        let mut list = ListState::default().with_selected(Some(selected));
        let height = if area.height >= 4 { 2 } else { 1 };
        area.height -= area.height % height;
        let items = rows.into_iter().map(|(path, touch)| {
            let path = aw_editor::display(label(path));
            let title = truncate_cells(&format!("{}  {path}", touch.operation), area.width.into());
            let mut lines = vec![Line::raw(title)];
            if height == 2 {
                let meta = format!(
                    "  {} · {}",
                    age_seconds(touch.at),
                    aw_editor::display(&self.snapshot.actor)
                );
                lines.push(Line::styled(
                    truncate_cells(&meta, area.width.into()),
                    muted,
                ));
            }
            ListItem::new(lines)
        });
        let style = if self.layout.focused == pane {
            palette.selected_style()
        } else {
            Style::default()
        };
        frame.render_stateful_widget(List::new(items).highlight_style(style), area, &mut list);
        let first = list.offset();
        self.nav
            .get_mut(&(pane, Navigator::Files))
            .unwrap()
            .touched
            .selected = selected;
        for row in first..count {
            if area.is_empty() {
                break;
            }
            self.hit(
                chrome::take_rows(&mut area, height),
                Hit::NavigatorRow {
                    pane,
                    kind: Navigator::Files,
                    row,
                },
            );
        }
    }
}

#[cfg(test)]
#[test]
fn touched_tracks_the_latest_observation_and_preserves_both_cursors() {
    use aw_tools::filesystem::direct::FileFact;
    let mut activity = Activity::default();
    activity.record(1, "root".into(), None, FileFact::Listed(String::new()));
    activity.record(1, "notes".into(), None, FileFact::Read("notes".into()));
    let mut state = NavState {
        selected: 4,
        filter: "work".into(),
        ..Default::default()
    };
    state.touched.active = true;
    let rows: Vec<_> = state
        .touched
        .rows(&activity)
        .map(|(p, t)| (label(p), t.operation))
        .collect();
    assert_eq!(rows, [(".", "ls"), ("notes", "read")]);
    *state.selection() = 1;
    let mut next = activity.clone();
    next.record(2, "extra".into(), None, FileFact::Read("extra".into()));
    next.record(2, "again".into(), None, FileFact::Read("notes".into()));
    state.touched.reconcile(Some(&activity), Some(&next));
    let (path, latest) = state
        .touched
        .rows(&next)
        .nth(state.touched.selected)
        .unwrap();
    assert_eq!((path, latest.call.as_str()), ("notes", "again"));
    state.set_query("NOT".into());
    assert_eq!(state.touched.rows(&next).count(), 1);
    state.touched.active = false;
    assert_eq!(state.query(), "work");
    assert_eq!(*state.selection(), 4);
}
