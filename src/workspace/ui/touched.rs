//! Transient filters over one exact local reader. Only an explicit Changed
//! check reads files; never scan a tree or infer edits from Git.
use super::*;
use aw::file_activity::{Activity, Change, Touch, Version};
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
    changed_only: bool,
    // Touched can explain which edits left Changed at this same check.
    check: Check,
}

#[derive(Default)]
enum Check {
    #[default]
    Unavailable,
    Pending(Arc<()>),
    Ready(Review),
}

#[derive(Clone, Copy)]
struct Compared {
    version: Option<Version>,
    change: Option<Change>,
}

#[derive(Default)]
struct Review {
    // Same ordinals as changed_path. No entry for reads or withheld paths.
    paths: Vec<Option<Compared>>,
    incomplete: bool,
    changed: usize,
    other: usize,
    unknown: usize,
    baseline: usize,
}

impl Review {
    fn new(activity: &Activity, inspected: &InspectedPaths) -> Self {
        let mut review = Self {
            incomplete: inspected.incomplete,
            ..Self::default()
        };
        for (path, _) in activity.paths() {
            let edit = activity.edit(path);
            let Some((edit, &version)) = edit.zip(inspected.paths.get(path)) else {
                review.incomplete |= edit.is_some();
                review.paths.push(None);
                continue;
            };
            let change = edit.compare(version);
            match change {
                Some(Change::Changed) => review.changed += 1,
                Some(Change::Other) => review.other += 1,
                Some(Change::Unverified) => review.unknown += 1,
                None => review.baseline += 1,
            }
            review.paths.push(Some(Compared { version, change }));
        }
        review.incomplete |= review.unknown > 0;
        review
    }
}

impl Check {
    fn at(&self, ordinal: usize) -> Option<Compared> {
        let Self::Ready(review) = self else {
            return None;
        };
        *review.paths.get(ordinal)?
    }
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
        self.touched.cancel_pending();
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

fn in_scope<'a>(
    observed: Option<(&Access, &'a Activity)>,
    scope: &ScopeId,
) -> Option<&'a Activity> {
    let (reader, activity) = observed?;
    (reader.scope_id() == scope).then_some(activity)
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
        self.changed_only
    }

    pub(super) fn preview_note(
        &self,
        activity: &Activity,
        path: &str,
        preview: Option<Version>,
    ) -> Option<&'static str> {
        let ordinal = activity.paths().position(|(p, _)| p == path)?;
        let checked = self.check.at(ordinal)?;
        Some(match (checked.version, preview) {
            (_, None) => "Preview unavailable",
            (None, _) => "No version at check",
            (Some(a), Some(b)) if a != b => "Preview differs from check",
            _ if checked.change.is_none() => "Preview matches check · before first edit",
            _ => "Preview matches check",
        })
    }

    fn cancel_pending(&mut self) {
        if matches!(self.check, Check::Pending(_)) {
            self.check = Check::Unavailable;
        }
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
        self.check = Check::Unavailable;
        self.changed.selected = 0;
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
        self.position()
            .rows(activity, self.changed_only.then_some(&self.check))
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
                let change = check.at(ordinal)?.change?;
                (&activity.edit(path)?.touch, Some(change))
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
    pub(super) fn pane_activity(&self, pane: Id) -> Option<&Activity> {
        in_scope(
            self.snapshot.observations(&self.file_scopes),
            self.layout.files_scope_for(pane)?,
        )
    }

    // Keep the selected path across new observations, without caching names
    // past the reader's lifetime. An old mouse row must not open a new path.
    pub(super) fn update_touched(&mut self, next: &Snapshot) {
        let before = self.snapshot.observations(&self.file_scopes);
        let after = next.observations(&self.file_scopes);
        match (before, after) {
            (None, None) => return,
            (Some((_, a)), Some((_, b))) if std::ptr::eq(a, b) => return,
            _ => {}
        }
        let lost =
            before.is_some_and(|(old, _)| after.is_none_or(|(new, _)| !old.same_binding(new)));
        for (&(pane, kind), state) in &mut self.nav {
            if kind != Navigator::Files {
                continue;
            }
            let Some((scope, _, _)) = self.file_bindings.get(&pane) else {
                continue;
            };
            let (before, after) = (in_scope(before, scope), in_scope(after, scope));
            if before.is_none() && after.is_none() {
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
        if lost {
            self.retire_observation_rows();
        }
    }

    fn local_files_pane(&self, pane: Id) -> Option<&ScopeId> {
        if !cfg!(target_os = "linux")
            || !matches!(
                self.layout.panes.get(&pane),
                Some(Pane::Navigator {
                    kind: Navigator::Files
                })
            )
        {
            return None;
        }
        let scope = self.layout.files_scope_for(pane)?;
        self.file_scopes.label(scope)?;
        Some(scope)
    }

    pub(super) fn toggle_touched(&mut self, pane: Id) {
        if self.local_files_pane(pane).is_none() {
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
        let Some(access) = self
            .local_files_pane(pane)
            .and_then(|scope| self.file_scopes.access(scope))
        else {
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
        if matches!(cursor.check, Check::Pending(_)) {
            return;
        }
        if cursor.changed_only && matches!(cursor.check, Check::Ready(_)) {
            // Navigation and Recheck can arrive before the next paint.
            // A restored path can leave the filtered list empty. Keep its
            // slot until the user selects another row or changes the filter.
            let row = cursor.rows(activity).nth(cursor.changed.selected);
            cursor.changed_path = row.map(|row| row.ordinal).or(cursor.changed_path);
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
        let cursor = &mut self.nav.get_mut(&(pane, Navigator::Files)).unwrap().touched;
        cursor.changed_only = true;
        cursor.check = match self.background.try_submit_with_panic(
            "check edits",
            move || {
                let inspected = history.upgrade().and_then(|h| {
                    h.inspect_edits(&access, selected, || request.strong_count() != 0)
                });
                reply(request, inspected);
            },
            move || failed(retry, None),
        ) {
            Ok(()) => Check::Pending(pending),
            Err(error) => {
                self.notice = error.to_string();
                Check::Unavailable
            }
        };
    }

    #[cfg(target_os = "linux")]
    pub(super) fn apply_checked_edits(&mut self, reply: Reply) {
        let Some(scope) = self.local_files_pane(reply.pane) else {
            return;
        };
        let Some(activity) = in_scope(self.snapshot.observations(&self.file_scopes), scope) else {
            return;
        };
        let Some(state) = self.nav.get_mut(&(reply.pane, Navigator::Files)) else {
            return;
        };
        let cursor = &mut state.touched;
        let Check::Pending(pending) = &cursor.check else {
            return;
        };
        if reply.request.ptr_eq(&Arc::downgrade(pending)) {
            cursor.check = match reply.inspected {
                Some(inspected) => Check::Ready(Review::new(activity, &inspected)),
                None => Check::Unavailable,
            };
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
        cursor.changed_only = false;
        cursor.cancel_pending();
        if !active {
            cursor.check = Check::Unavailable;
        }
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
        if self.layout.focused != pane || self.local_files_pane(pane).is_none() {
            return;
        }
        let cursor = &self.nav[&(pane, Navigator::Files)].touched;
        let Some(Row { path, touch, .. }) = self
            .pane_activity(pane)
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
        if self.pane_activity(pane).is_some() {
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
        let Some(activity) = self.pane_activity(pane) else {
            frame.render_widget(
                Paragraph::new("History unavailable\nLocal prompts only\nNot restored on resume")
                    .style(muted),
                area,
            );
            return;
        };
        let mut incomplete = activity.incomplete || activity.paths().any(|(_, t)| t.omitted);
        let show_totals = area.height >= 8;
        let mut note = |text: &str| {
            frame.render_widget(
                Paragraph::new(text).style(muted),
                chrome::take_rows(&mut area, 1),
            );
        };
        if cursor.changed_only {
            let Check::Ready(totals) = &cursor.check else {
                note(if matches!(cursor.check, Check::Pending(_)) {
                    "Checking edits…"
                } else {
                    "Unavailable · c retry"
                });
                return;
            };
            incomplete |= totals.incomplete;
            note(if incomplete {
                "At check · partial"
            } else {
                "Edits at last check"
            });
            if show_totals && totals.changed + totals.other > 0 {
                note(&format!(
                    "{} changed · {} other",
                    totals.changed, totals.other
                ));
            }
            if show_totals && totals.unknown > 0 {
                note(&format!("{} unverified", totals.unknown));
            }
            if show_totals && totals.baseline > 0 {
                note(&format!("{} pre-edit · f", totals.baseline));
            }
        } else {
            note(if incomplete {
                "Partial · some omitted"
            } else {
                "Local prompts · no shell"
            });
            if matches!(&cursor.check, Check::Ready(review) if review.baseline > 0) {
                note("↺ Pre-edit at check");
            }
        }
        let position = cursor.position();
        if !position.filter.is_empty() {
            note(&format!("filter: {}", aw_editor::display(&position.filter)));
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
            let compared = cursor.check.at(row.ordinal);
            let marker = if compared.is_some_and(|c| c.change.is_none()) {
                "↺ "
            } else {
                ""
            };
            let title = truncate_cells(&format!("{marker}{kind}  {path}"), area.width.into());
            let mut lines = vec![Line::raw(title)];
            if height == 2 {
                let meta = match row.change {
                    Some(Change::Other) => "Mixed or different".into(),
                    Some(Change::Unverified) if compared.is_some_and(|c| c.version.is_some()) => {
                        "Before unknown".into()
                    }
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
    let review = Review::new(&activity, &inspected);
    assert!(review.incomplete);
    assert_eq!(
        (
            review.changed,
            review.other,
            review.unknown,
            review.baseline
        ),
        (1, 1, 2, 1)
    );
    let mut cursor = Cursor {
        active: true,
        changed_only: true,
        check: Check::Ready(review),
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
    cursor.changed_only = false;
    assert_eq!(cursor.rows(&activity).count(), 5);
    assert_eq!(
        cursor.preview_note(&activity, "restored", Some([1; 32])),
        Some("Preview matches check · before first edit")
    );
    assert_eq!(
        cursor.preview_note(&activity, "other", Some([4; 32])),
        Some("Preview differs from check")
    );
    assert_eq!(
        cursor.preview_note(&activity, "unreadable", Some([2; 32])),
        Some("No version at check")
    );
    cursor.changed_path = Some(1); // other
    let mut next = activity.clone();
    next.record(3, "first".into(), None, FileFact::Read("another".into()));
    cursor.reconcile(Some(&activity), Some(&next));
    assert_eq!(cursor.changed_path, Some(2));
    assert!(cursor.preview_note(&next, "other", Some([3; 32])).is_none());
    cursor.changed_only = true;
    cursor.changed.filter = "other".into();
    cursor.reconcile(Some(&next), None);
    assert!(cursor.changed.filter.is_empty());
    assert_eq!(cursor.changed_path, None);
    assert!(cursor.rows(&activity).next().is_none());
    cursor.changed_only = false;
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
    state.touched.check = Check::Pending(request);
    state.park_files();
    assert!(retired.upgrade().is_none());
    assert!(matches!(state.touched.check, Check::Unavailable));
    assert_eq!(state.query(), "NOT");
    state.touched.active = false;
    assert_eq!(state.query(), "work");
    assert_eq!(*state.selection(), 4);
}
