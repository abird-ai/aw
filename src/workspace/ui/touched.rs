//! Transient filters over one launch reader. Only an explicit Changed
//! check reads files; never scan a tree or infer edits from Git.
use super::*;
use aw::file_activity::{Activity, Change, Touch};
use aw_tools_adapter::browse::InspectedPaths;

#[derive(Default)]
struct Position {
    selected: usize,
    filter: String,
}

#[derive(Default)]
pub(super) struct Cursor {
    pub active: bool,
    latest: Position,
    changed: Position,
    // Ordinal in the unfiltered history, not the last check's visible rows.
    changed_path: Option<usize>,
    check: Option<Check>,
}

#[derive(Default)]
struct Check {
    pending: Option<Arc<()>>,
    inspected: Option<InspectedPaths>,
}

#[cfg(target_os = "linux")]
pub(super) struct Reply {
    pane: Id,
    request: std::sync::Weak<()>,
    inspected: Option<InspectedPaths>,
}

impl NavState {
    pub(super) fn park_files(&mut self) {
        // An interrupted list or search isn't a completed (possibly empty)
        // result. Do not resubmit recursive searches on return.
        if self.pending.is_some() || self.search_pending.is_some() {
            *self = Self {
                touched: std::mem::take(&mut self.touched),
                display: self.display,
                ..Default::default()
            };
        }
        // An in-flight check needs an explicit retry. Completed checks
        // remain labelled as snapshots until new history invalidates them.
        if let Some(check) = &mut self.touched.check {
            check.pending = None;
        }
    }

    pub(super) fn selection(&mut self) -> &mut usize {
        if self.touched.active {
            &mut self.touched.position_mut().selected
        } else {
            &mut self.selected
        }
    }

    pub(super) fn query(&self) -> &str {
        if self.touched.active {
            &self.touched.position().filter
        } else {
            &self.filter
        }
    }

    pub(super) fn set_query(&mut self, query: String) {
        if self.touched.active {
            if self.touched.checking_edits() {
                self.touched.changed_path = None;
            }
            self.touched.position_mut().filter = query;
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

struct Row<'a> {
    ordinal: usize,
    path: &'a str,
    touch: &'a Touch,
    change: Option<Change>,
}

impl Cursor {
    pub(super) fn checking_edits(&self) -> bool {
        self.check.is_some()
    }

    fn position(&self) -> &Position {
        if self.checking_edits() {
            &self.changed
        } else {
            &self.latest
        }
    }

    fn position_mut(&mut self) -> &mut Position {
        if self.checking_edits() {
            &mut self.changed
        } else {
            &mut self.latest
        }
    }

    fn reconcile(&mut self, before: Option<&Activity>, after: Option<&Activity>) {
        if after.is_none() {
            self.latest = Position::default();
            self.changed = Position::default();
        }
        // Remap while both histories are visible. Never retain a path name
        // or a checked version across a reader change.
        self.changed_path = self.changed_path.and_then(|ordinal| {
            let (selected, _) = before?.paths().nth(ordinal)?;
            after?.paths().position(|(path, _)| path == selected)
        });
        // Drop both checked versions and any in-flight request on publication.
        if let Some(check) = &mut self.check {
            *check = Check::default();
            self.changed.selected = 0;
        }
        let selected = before.and_then(|a| self.latest.rows(a, None).nth(self.latest.selected));
        self.latest.selected = selected
            .and_then(|row| {
                self.latest
                    .rows(after?, None)
                    .position(|r| r.path == row.path)
            })
            .unwrap_or_default();
    }

    fn rows<'a>(&'a self, activity: &'a Activity) -> impl Iterator<Item = Row<'a>> {
        self.position().rows(activity, self.check.as_ref())
    }
}

impl Position {
    fn rows<'a>(
        &self,
        activity: &'a Activity,
        check: Option<&'a Check>,
    ) -> impl Iterator<Item = Row<'a>> {
        let query = self.filter.trim().to_lowercase();
        let paths = activity.paths().enumerate();
        paths.filter_map(move |(ordinal, (path, timeline))| {
            if !query.is_empty() && !label(path).to_lowercase().contains(&query) {
                return None;
            }
            let (touch, change) = if let Some(check) = check {
                let current = check.inspected.as_ref()?.paths.get(path)?;
                let edit = activity.edit(path)?;
                (&edit.touch, Some(edit.compare(*current)?))
            } else {
                (&timeline.events.back()?.touch, None)
            };
            Some(Row {
                ordinal,
                path,
                touch,
                change,
            })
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
                || !self
                    .file_bindings
                    .get(&pane)
                    .is_some_and(|(scope, _, _)| *scope == ScopeId::launch())
            {
                continue;
            }
            // Parked panes must not revive an earlier Actor's checked rows.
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

    fn launch_files_pane(&self, pane: Id) -> bool {
        cfg!(target_os = "linux")
            && self.layout.files_scope_for(pane) == Some(&ScopeId::launch())
            && matches!(
                self.layout.panes.get(&pane),
                Some(Pane::Navigator {
                    kind: Navigator::Files
                })
            )
    }

    pub(super) fn toggle_touched(&mut self, pane: Id) {
        if !self.launch_files_pane(pane) {
            return;
        }
        self.apply(Action::Focus(pane));
        self.input = false;
        let cursor = &self
            .nav
            .entry((pane, Navigator::Files))
            .or_default()
            .touched;
        let show = !cursor.active || cursor.checking_edits();
        self.set_touched(pane, show);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn check_edits(&mut self, pane: Id) {
        if !self.launch_files_pane(pane) {
            return;
        }
        let Some(access) = self.file_scopes.access(&ScopeId::launch()) else {
            return;
        };
        let Some((history, activity)) = self.snapshot.file_activity.as_ref().and_then(|h| {
            h.visible(&self.snapshot, &access)
                .map(|a| (Arc::downgrade(h), a))
        }) else {
            self.notice = "File history unavailable".into();
            return;
        };
        let cursor = &mut self
            .nav
            .entry((pane, Navigator::Files))
            .or_default()
            .touched;
        if let Some(check) = &cursor.check {
            if check.pending.is_some() {
                return;
            }
            if check.inspected.is_some() {
                // Navigation and Recheck can arrive before the next paint.
                let row = cursor.rows(activity).nth(cursor.changed.selected);
                cursor.changed_path = row.map(|row| row.ordinal);
            }
        }
        let selected = cursor.changed_path;
        self.apply(Action::Focus(pane));
        self.input = false;
        self.set_touched(pane, true);
        // Only this view owns the token. A new observation, pane removal
        // or filter switch retires the pending check and any late reply.
        let pending = Arc::new(());
        let request = Arc::downgrade(&pending);
        let out = self.background_tx.clone();
        let reply = move |request, inspected| {
            let _ = out.blocking_send(UiBackgroundResult::CheckedEdits(Reply {
                pane,
                request,
                inspected,
            }));
        };
        let failed = reply.clone();
        let retry = request.clone();
        let check = &mut self
            .nav
            .get_mut(&(pane, Navigator::Files))
            .unwrap()
            .touched
            .check;
        match self.background.try_submit_with_panic(
            "check edits",
            move || {
                let inspected = history.upgrade().and_then(|h| {
                    h.inspect_edits(&access, selected, || request.strong_count() != 0)
                });
                reply(request, inspected);
            },
            move || failed(retry, None),
        ) {
            Ok(()) => {
                *check = Some(Check {
                    pending: Some(pending),
                    inspected: None,
                })
            }
            Err(error) => {
                *check = Some(Check::default());
                self.notice = error.to_string();
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn apply_checked_edits(&mut self, reply: Reply) {
        if !self.launch_files_pane(reply.pane) {
            return;
        }
        let Some(access) = self.file_scopes.access(&ScopeId::launch()) else {
            return;
        };
        let Some(activity) = visible(&self.snapshot, &access) else {
            return;
        };
        let Some(state) = self.nav.get_mut(&(reply.pane, Navigator::Files)) else {
            return;
        };
        let cursor = &mut state.touched;
        let Some(check) = &mut cursor.check else {
            return;
        };
        if check
            .pending
            .as_ref()
            .is_some_and(|pending| reply.request.ptr_eq(&Arc::downgrade(pending)))
        {
            check.pending = None;
            check.inspected = reply.inspected;
            if let Some(ordinal) = cursor.changed_path {
                let selected = cursor.rows(activity).position(|r| r.ordinal == ordinal);
                if let Some(selected) = selected {
                    cursor.changed.selected = selected;
                }
            }
        }
    }

    pub(super) fn set_touched(&mut self, pane: Id, active: bool) {
        // A click can change the list while its filter editor is still open.
        if matches!(self.search.as_ref().map(|s| &s.target),
            Some(SearchTarget::Navigator { pane: id, kind: Navigator::Files }) if *id == pane)
        {
            self.search = None;
        }
        let cursor = &mut self
            .nav
            .entry((pane, Navigator::Files))
            .or_default()
            .touched;
        cursor.active = active;
        cursor.check = None;
        self.hit_regions.retain(|region| {
            #[cfg(target_os = "linux")]
            if matches!(region.hit, Hit::Control(Control::Changed(id, _)) if id == pane) {
                return false;
            }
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
        let Some(Row { path, touch, .. }) = self
            .launch_activity()
            .and_then(|a| cursor.rows(a).nth(cursor.position().selected))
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

    pub(super) fn file_filters(&mut self, frame: &mut Frame<'_>, pane: Id, area: Rect) {
        let cursor = &self.nav[&(pane, Navigator::Files)].touched;
        let changed = cursor.checking_edits();
        let label = if cursor.active && !changed {
            "f All files"
        } else {
            "f Touched"
        };
        self.link(frame, area, label, Control::Touched(pane));
        #[cfg(target_os = "linux")]
        if self.launch_activity().is_some() {
            let offset = area.width.min(label.len() as u16 + 2);
            self.link(
                frame,
                Rect {
                    x: area.x + offset,
                    width: area.width - offset,
                    ..area
                },
                if changed { "c Recheck" } else { "c Changed" },
                Control::Changed(pane, self.snapshot.generation),
            );
        }
    }

    pub(super) fn draw_touched(&mut self, frame: &mut Frame<'_>, pane: Id, mut area: Rect) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let muted = Style::default().fg(palette.muted);
        self.file_filters(frame, pane, chrome::take_rows(&mut area, 1));
        let cursor = &self.nav[&(pane, Navigator::Files)].touched;
        let Some(activity) = self
            .launch_activity()
            .filter(|_| self.layout.files_scope_for(pane) == Some(&ScopeId::launch()))
        else {
            frame.render_widget(Paragraph::new("History unavailable").style(muted), area);
            return;
        };
        let mut incomplete = activity.incomplete || activity.paths().any(|(_, t)| t.omitted);
        if let Some(check) = &cursor.check {
            let Some(inspected) = &check.inspected else {
                let status = if check.pending.is_some() {
                    "Checking edits…"
                } else {
                    "Unavailable · c retry"
                };
                frame.render_widget(Paragraph::new(status).style(muted), area);
                return;
            };
            incomplete |= inspected.incomplete;
        }
        let note = match (cursor.checking_edits(), incomplete) {
            (true, true) => "At check · partial",
            (true, false) => "Edits at last check",
            (false, true) => "Partial · some omitted",
            (false, false) => "Local prompts · no shell",
        };
        frame.render_widget(
            Paragraph::new(note).style(muted),
            chrome::take_rows(&mut area, 1),
        );
        let position = cursor.position();
        if !position.filter.is_empty() {
            frame.render_widget(
                Paragraph::new(format!("filter: {}", aw_editor::display(&position.filter)))
                    .style(muted),
                chrome::take_rows(&mut area, 1),
            );
        }
        let rows: Vec<_> = cursor.rows(activity).collect();
        if rows.is_empty() {
            let msg = if !position.filter.is_empty() {
                "No matches"
            } else if incomplete {
                "No visible results"
            } else if cursor.checking_edits() {
                "No outstanding edits"
            } else {
                "No observed paths"
            };
            frame.render_widget(Paragraph::new(msg).style(muted), area);
            return;
        }
        let selected = position.selected.min(rows.len() - 1);
        let ordinal = rows[selected].ordinal;
        let count = rows.len();
        let mut list = ListState::default().with_selected(Some(selected));
        let height = if area.height >= 4 { 2 } else { 1 };
        area.height -= area.height % height;
        let items = rows.into_iter().map(|row| {
            let path = aw_editor::display(label(row.path));
            let kind = match row.change {
                Some(Change::Changed) => "Changed",
                Some(Change::Other) => "Other",
                Some(Change::Unverified) => "Edited ?",
                None => row.touch.operation,
            };
            let title = truncate_cells(&format!("{kind}  {path}"), area.width.into());
            let mut lines = vec![Line::raw(title)];
            if height == 2 {
                let meta = match row.change {
                    Some(Change::Other) => "Mixed or different".into(),
                    Some(Change::Unverified) => "Diff unavailable".into(),
                    _ => format!(
                        "  {} · {}",
                        age_seconds(row.touch.at),
                        aw_editor::display(&self.snapshot.actor)
                    ),
                };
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
        let cursor = &mut self.nav.get_mut(&(pane, Navigator::Files)).unwrap().touched;
        cursor.position_mut().selected = selected;
        if cursor.checking_edits() {
            cursor.changed_path = Some(ordinal);
        }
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
fn changed_uses_the_edit_not_the_latest_touch_and_retires_old_checks() {
    use aw_tools::filesystem::{direct::FileFact, schema::Tool};
    let mut activity = Activity::default();
    let mut inspected = InspectedPaths::default();
    for (path, before, current) in [
        ("changed", Some(1), Some(2)),
        ("restored", Some(1), Some(1)),
        ("other", Some(1), Some(3)),
        ("unknown", None, Some(2)),
        ("unreadable", Some(1), None),
    ] {
        activity.record(
            1,
            "publish".into(),
            None,
            FileFact::Published {
                path: path.into(),
                tool: Tool::Write,
                before: before.map(|v| [v; 32]),
                after: [2; 32],
            },
        );
        activity.record(2, "later".into(), None, FileFact::Read(path.into()));
        inspected
            .paths
            .insert(path.into(), current.map(|v| [v; 32]));
    }
    let mut cursor = Cursor {
        active: true,
        check: Some(Check {
            pending: None,
            inspected: Some(inspected),
        }),
        ..Default::default()
    };
    let rows: Vec<_> = cursor
        .rows(&activity)
        .map(|r| {
            assert_eq!(r.touch.call, "publish");
            (r.path, r.change.unwrap())
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("changed", Change::Changed),
            ("other", Change::Other),
            ("unknown", Change::Unverified),
            ("unreadable", Change::Unverified),
        ]
    );
    cursor.changed_path = Some(1); // other
    let mut next = activity.clone();
    next.record(3, "first".into(), None, FileFact::Read("another".into()));
    cursor.reconcile(Some(&activity), Some(&next));
    assert_eq!(cursor.changed_path, Some(2));
    cursor.changed.filter = "other".into();
    cursor.reconcile(Some(&next), None);
    assert!(cursor.changed.filter.is_empty());
    assert_eq!(cursor.changed_path, None);
    assert!(cursor.rows(&activity).next().is_none());
    cursor.check = None;
    assert_eq!(cursor.rows(&activity).count(), 5);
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
        .map(|row| (label(row.path), row.touch.operation))
        .collect();
    assert_eq!(rows, [(".", "ls"), ("notes", "read")]);
    *state.selection() = 1;
    let mut next = activity.clone();
    next.record(2, "extra".into(), None, FileFact::Read("extra".into()));
    next.record(2, "again".into(), None, FileFact::Read("notes".into()));
    state.touched.reconcile(Some(&activity), Some(&next));
    let Row {
        path,
        touch: latest,
        ..
    } = state
        .touched
        .rows(&next)
        .nth(state.touched.position().selected)
        .unwrap();
    assert_eq!((path, latest.call.as_str()), ("notes", "again"));
    state.set_query("NOT".into());
    assert_eq!(state.touched.rows(&next).count(), 1);
    let request = Arc::new(());
    let retired = Arc::downgrade(&request);
    state.touched.check = Some(Check {
        pending: Some(request),
        inspected: None,
    });
    state.park_files();
    assert!(retired.upgrade().is_none());
    assert!(state.touched.check.as_ref().unwrap().pending.is_none());
    state.touched.check = None;
    assert_eq!(state.query(), "NOT");
    state.touched.active = false;
    assert_eq!(state.query(), "work");
    assert_eq!(*state.selection(), 4);
}
