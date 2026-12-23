//! Live, bounded owner projection. Never reconstruct effects from a prompt,
//! transcript, Git path, or the display name of a tool.
use super::*;
use aw_tools::filesystem::direct::FileFact;
use serde_json::{json, Value};
use std::collections::VecDeque;

const HISTORY_LIMIT: usize = 32;

type Version = [u8; 32];

#[derive(Clone, Serialize)]
struct Touch {
    operation: &'static str,
    turn: u64,
    call: String,
    at: u64,
}

#[derive(Clone)]
struct Edit {
    touch: Touch,
    before: Option<Version>,
    after: Version,
    mixed: bool,
    changed: bool,
}

impl Edit {
    fn status(&self, current: Option<Version>) -> Option<&'static str> {
        match current {
            Some(version) if Some(version) == self.before => None,
            Some(version) if self.mixed || version != self.after => Some("other"),
            Some(_) if self.before.is_some() => Some("changed"),
            _ => Some("unverified"),
        }
    }
}

// Per-call endpoints are distinct from the aggregate working-set baseline.
// Replacement text stays in the original ToolRecord, never in this cache.
#[derive(Clone)]
struct Observation {
    touch: Touch,
    versions: Option<(Option<Version>, Version)>,
}

#[derive(Clone, Default)]
struct Timeline {
    events: VecDeque<Observation>,
    omitted: bool,
}

fn version_label(version: Version) -> String {
    format!("{:x}", sha2::digest::Output::<Sha256>::from(version))
}

#[derive(Clone, Default)]
pub(in crate::web) struct Activity {
    touched: BTreeMap<String, Arc<Timeline>>,
    edits: BTreeMap<String, Edit>,
    incomplete: bool,
}

fn allowed(path: &str) -> bool {
    surface_read::guarded_file_path(path)
        && !path
            .split('/')
            .any(|part| part.eq_ignore_ascii_case(".git"))
        && !path.contains([
            '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}',
        ])
}

impl Activity {
    fn record(&mut self, turn: u64, call: String, fact: FileFact) {
        let (path, operation, versions) = match fact {
            FileFact::Listed(path) => (path, "ls", None),
            FileFact::Read(path) => (path, "read", None),
            FileFact::Published {
                path,
                tool,
                before,
                after,
            } => (path, tool.name(), Some((before, after))),
        };
        if !(path.is_empty() && operation == "ls" || allowed(&path))
            || self.touched.len() >= aw_surfaces::MAX_OBSERVED_PATHS
                && !self.touched.contains_key(&path)
            || call.len() > 512
        {
            self.incomplete = true;
            return;
        }
        let touch = Touch {
            operation,
            turn,
            call,
            at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        if let Some((before, after)) = versions {
            // A gap invalidates the chain. A blind write never proves creation.
            let previous = self.edits.get(&path);
            let mixed =
                previous.is_some_and(|edit| edit.mixed || before.is_some_and(|v| v != edit.after));
            let base = previous.map_or(before, |edit| edit.before);
            self.edits.insert(
                path.clone(),
                Edit {
                    touch: touch.clone(),
                    before: before.and(base),
                    after,
                    mixed,
                    changed: before.is_some_and(|v| v != after)
                        || previous.is_some_and(|e| e.changed),
                },
            );
        }
        let timeline = Arc::make_mut(self.touched.entry(path).or_default());
        if timeline.events.len() == HISTORY_LIMIT {
            timeline.events.pop_front();
            timeline.omitted = true;
        }
        timeline.events.push_back(Observation { touch, versions });
    }

    fn history(&self, path: &str, current: Version) -> Value {
        let timeline = self.touched.get(path);
        let mut events = Vec::new();
        for event in timeline.into_iter().flat_map(|line| &line.events) {
            let mut row = json!(event.touch);
            if let Some((before, after)) = event.versions {
                row["before"] = json!(before.map(version_label));
                row["after"] = version_label(after).into();
            }
            events.push(row);
        }
        let status = self.edits.get(path).map(|edit| {
            edit.status(Some(current)).unwrap_or(if edit.changed {
                "restored"
            } else {
                "unchanged"
            })
        });
        json!({
            "path":path, "current":version_label(current), "status":status, "events":events,
            "omitted":timeline.is_some_and(|line| line.omitted), "incomplete":self.incomplete,
        })
    }

    fn project(self, mut current: aw_surfaces::FileInspection, changes: bool) -> Value {
        let mut rows = BTreeMap::new();
        let mut incomplete = self.incomplete || current.incomplete;
        for (path, version) in current.paths {
            let (status, touch) = if changes {
                let Some(edit) = self.edits.get(&path) else {
                    continue;
                };
                let Some(status) = edit.status(version) else {
                    continue;
                };
                (status, &edit.touch)
            } else {
                (
                    "touched",
                    &self.touched[&path]
                        .events
                        .back()
                        .expect("recorded touch")
                        .touch,
                )
            };
            rows.insert(
                path.clone(),
                json!({"path":path, "status":status, "touch":touch}),
            );
        }
        let git = current.git.is_some();
        for change in current.git.take().into_iter().flatten() {
            let Ok(path) = std::str::from_utf8(change.path.bytes()) else {
                continue;
            };
            if !allowed(path) {
                incomplete = true;
                continue;
            }
            let row = rows
                .entry(path.to_owned())
                .or_insert_with(|| json!({"path":path, "status":"other"}));
            let group = change.group.label();
            row["git"][group] = json!(change.code);
            row["deleted"] = json!(
                row["git"]["Unstaged"] == "D"
                    || row["git"]["Staged"] == "D" && row["git"]["Untracked"].is_null()
            );
        }
        json!({"rows":rows.into_values().collect::<Vec<_>>(), "git":git, "incomplete":incomplete})
    }
}

fn selection(snapshot: &Snapshot) -> Option<(&str, &str)> {
    snapshot
        .saved
        .as_ref()
        .map(|s| (s.session_id.as_str(), s.branch_id.as_str()))
}

pub(in crate::web) async fn observe<F: std::future::Future>(
    app: &AppState,
    run_id: u64,
    run: F,
) -> F::Output {
    let Some(host) = app.0.surfaces.as_ref().filter(|_| {
        !app.0.owned_sessions_only
            && app.0.local_settings.is_some()
            && require_owner_settings(app).is_ok()
    }) else {
        return run.await;
    };
    let Some(root_id) = host.file_root_identity() else {
        return run.await;
    };
    let session = app.0.session.clone();
    aw_tools_adapter::native_filesystem::observe_files(
        Arc::new(move |ctx, fact| {
            if ctx.actor != session.actor || ctx.root_id != root_id {
                return;
            }
            let mut state = lock(&session.state);
            if state
                .snapshot
                .pending
                .as_ref()
                .is_some_and(|p| p.run_id == run_id)
                && selection(&state.snapshot)
                    == ctx
                        .scope
                        .as_ref()
                        .map(|s| (s.session_id.as_str(), s.branch_id.as_str()))
                && !state.snapshot.saved.as_ref().is_some_and(|s| s.imported)
            {
                state.files.record(ctx.turn_id, ctx.call_id, fact);
            }
        }),
        run,
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    source_id: String,
    scope_id: String,
    instance: String,
    expected_revision: u64,
    session_id: Option<String>,
    branch_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::web) struct Request {
    #[serde(flatten)]
    target: Target,
    changes: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::web) struct HistoryRequest {
    target: Target,
    path: String,
}

fn stale() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "File activity owner or selection changed",
    )
}

impl Target {
    fn check<'a>(
        &self,
        app: &'a AppState,
        host: &Arc<aw_surfaces::SurfaceHost>,
    ) -> ApiResult<MutexGuard<'a, SessionState>> {
        if !auth_alive(app)
            || owner_scope(app, host) != Some(self.scope_id.as_str())
            || host.capabilities().source_id != self.source_id
        {
            return Err(stale());
        }
        let state = lock(&app.0.session.state);
        let snapshot = &state.snapshot;
        if snapshot.instance != self.instance
            || snapshot.revision != self.expected_revision
            || selection(snapshot).map(|s| s.0) != self.session_id.as_deref()
            || selection(snapshot).map(|s| s.1) != self.branch_id.as_deref()
        {
            return Err(stale());
        }
        Ok(state)
    }
}

pub(in crate::web) async fn history(
    Extension(app): Extension<AppState>,
    Json(HistoryRequest { target, path }): Json<HistoryRequest>,
) -> ApiResult<Json<Value>> {
    require_owner_settings(&app)?;
    if !allowed(&path) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid file history path",
        ));
    }
    let permit = surface_slot(&app)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let host = app.0.surfaces.as_ref().ok_or_else(stale)?;
        let prior = target.check(&app, host)?.files.touched.get(&path).cloned();
        // An old observation is not permission to disclose a file's history.
        let read = Command::View {
            source_id: target.source_id.clone(),
            scope_id: target.scope_id.clone(),
            request: aw_surfaces::ViewRequest::File { path: path.clone() },
        };
        let actor = app.0.session.actor.as_str();
        let value = host
            .execute_if(actor, read, || auth_alive(&app))
            .map_err(|_| {
                ApiError(
                    StatusCode::FORBIDDEN,
                    "File no longer readable in this scope",
                )
            })?;
        let current = Sha256::digest(
            value["result"]["text"]
                .as_str()
                .ok_or_else(stale)?
                .as_bytes(),
        )
        .into();
        // A concurrent observation must not be compared with an earlier read.
        let state = target.check(&app, host)?;
        match (prior, state.files.touched.get(&path)) {
            (None, None) => {}
            (Some(before), Some(after)) if Arc::ptr_eq(&before, after) => {}
            _ => return Err(stale()),
        }
        let mut view = state.files.history(&path, current);
        view["actor"] = actor.into();
        Ok(Json(view))
    })
    .await
    .map_err(|_| stale())?
}

pub(in crate::web) async fn activity(
    Extension(app): Extension<AppState>,
    Json(request): Json<Request>,
) -> ApiResult<Json<Value>> {
    require_owner_settings(&app)?;
    let permit = surface_slot(&app)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let host = app.0.surfaces.as_ref().ok_or_else(stale)?;
        let check = || request.target.check(&app, host);
        let files = check()?.files.clone();
        let paths = files
            .touched
            .keys()
            .map(|path| (path.as_str(), files.edits.contains_key(path)));
        let inspected = host
            .inspect_files_if(app.0.session.actor.as_str(), paths, request.changes, || {
                auth_alive(&app)
            })
            .map_err(|_| stale())?;
        let mut view = files.project(inspected, request.changes);
        view["actor"] = app.0.session.actor.as_str().into();
        drop(check()?);
        Ok(Json(view))
    })
    .await
    .map_err(|_| stale())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_activity_uses_the_first_preimage_and_keeps_reads_separate() {
        let mut files = Activity::default();
        let edit = |before: Option<u8>, after| FileFact::Published {
            path: "item".into(),
            tool: if before.is_some() {
                aw_tools::filesystem::schema::Tool::Edit
            } else {
                aw_tools::filesystem::schema::Tool::Write
            },
            before: before.map(|value| [value; 32]),
            after: [after; 32],
        };
        let view = |files: &Activity, version, changes| {
            let current = aw_surfaces::FileInspection {
                paths: BTreeMap::from([("item".into(), Some([version; 32]))]),
                ..Default::default()
            };
            files.clone().project(current, changes)["rows"].clone()
        };
        files.record(1, "a".into(), edit(Some(1), 2));
        files.record(2, "b".into(), edit(Some(2), 3));
        files.record(2, "c".into(), FileFact::Read("item".into()));
        let history = files.history("item", [3; 32]);
        assert_eq!(history["events"][0]["before"], "01".repeat(32));
        assert_eq!(
            history["events"][1]["before"],
            history["events"][0]["after"]
        );
        assert_eq!(history["events"][1]["after"], history["current"]);
        assert_eq!(history["events"][2]["operation"], "read");
        assert_eq!(files.history("item", [1; 32])["status"], "restored");
        assert_eq!(view(&files, 3, true)[0]["status"], "changed");
        assert_eq!(view(&files, 3, true)[0]["touch"]["call"], "b");
        assert_eq!(view(&files, 1, true), json!([]));
        assert_eq!(view(&files, 1, false)[0]["touch"]["call"], "c");
        assert_eq!(view(&files, 4, true)[0]["status"], "other");
        files.record(3, "d".into(), edit(Some(4), 5));
        assert_eq!(view(&files, 5, true)[0]["status"], "other");
        for i in 0..HISTORY_LIMIT {
            files.record(4, i.to_string(), FileFact::Read("item".into()));
        }
        let history = files.history("item", [5; 32]);
        assert_eq!(history["omitted"], true);
        assert_eq!(history["events"].as_array().unwrap().len(), HISTORY_LIMIT);
        assert_eq!(history["events"][0]["call"], "0");
        assert_eq!(history["status"], "other");
        let mut blind = Activity::default();
        blind.record(1, "a".into(), edit(None, 2));
        assert_eq!(view(&blind, 2, true)[0]["status"], "unverified");
    }
}
