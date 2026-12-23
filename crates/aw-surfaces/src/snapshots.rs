//! Owner-only snapshot reads. Not part of the remote/delegated View grammar.
use super::*;
use aw_git::{
    snapshot::{EntryKind, FileVersion, Snapshot, OVERVIEW_PAGE},
    RepoPath,
};

const MAX_SNAPSHOTS: usize = 32;

pub(super) struct Held {
    id: String,
    scope: String,
    snapshot: Snapshot,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitSnapshotRead {
    pub source_id: String,
    pub scope_id: String,
    pub request: GitSnapshotQuery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotRevision {
    pub snapshot_id: String,
    pub commit: String,
}

// Only omission selects the first parent. An explicit null is not a revision.
fn explicit_base<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<Option<SnapshotRevision>, D::Error> {
    SnapshotRevision::deserialize(input).map(Some)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum GitSnapshotQuery {
    SnapshotHead {},
    SnapshotBranch {
        inventory_id: String,
        item_id: String,
    },
    SnapshotCommit {
        snapshot_id: String,
        commit: String,
    },
    SnapshotLatest {
        snapshot_id: String,
    },
    SnapshotTree {
        snapshot_id: String,
        path: String,
    },
    SnapshotFileSearch {
        snapshot_id: String,
        query: String,
        page: u32,
    },
    SnapshotBlob {
        snapshot_id: String,
        path: String,
    },
    SnapshotOverview {
        snapshot_id: String,
        commit: String,
        #[serde(default, deserialize_with = "explicit_base")]
        base: Option<SnapshotRevision>,
        page: u32,
    },
    SnapshotCommits {
        snapshot_id: String,
        page: u32,
        #[serde(default)]
        query: String,
    },
    SnapshotHistory {
        snapshot_id: String,
        path: String,
        page: u32,
    },
    SnapshotChange {
        snapshot_id: String,
        commit: String,
        #[serde(default, deserialize_with = "explicit_base")]
        base: Option<SnapshotRevision>,
        path: String,
    },
    SnapshotCommitBlob {
        snapshot_id: String,
        commit: String,
        path: String,
    },
}

fn held<'a>(inner: &'a Inner, scope: &str, id: &str) -> Result<&'a Snapshot> {
    contract::id_check(id)?;
    let handle = inner
        .snapshots
        .iter()
        .find(|item| item.id == id)
        .ok_or(Error::Conflict("snapshot expired; reopen it from Git"))?;
    if handle.scope != scope {
        return Err(Error::Denied("snapshot belongs to another checkout"));
    }
    Ok(&handle.snapshot)
}

// Check both histories on every page and file read. Neither revision
// borrows reachability from the other branch or today's ref.
fn revisions(
    inner: &Inner,
    scope: &str,
    base: &SnapshotRevision,
    target: &Snapshot,
    commit: &str,
) -> Result<(Snapshot, Snapshot)> {
    let origin = held(inner, scope, &base.snapshot_id)?;
    if base.commit.eq_ignore_ascii_case(commit) {
        return Err(Error::Invalid("choose two different commits"));
    }
    Ok((
        origin.at_commit(&base.commit).map_err(unavailable)?,
        target.at_commit(commit).map_err(unavailable)?,
    ))
}

fn has_controls(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn check_query(query: &str) -> Result<()> {
    if query.len() > 256 || query.trim().is_empty() || has_controls(query) {
        return Err(Error::Invalid("snapshot search query"));
    }
    Ok(())
}

fn usable(path: &str) -> bool {
    path.len() <= 4096 && !path.contains('\\') && !has_controls(path)
}

fn relative(path: &str) -> Result<RepoPath> {
    if !usable(path) {
        return Err(Error::Invalid("unsupported snapshot path"));
    }
    RepoPath::new(path.as_bytes().to_vec()).map_err(|_| Error::Invalid("invalid snapshot path"))
}

fn unavailable(error: aw_git::Error) -> Error {
    match error {
        aw_git::Error::Stale => Error::Conflict("branch changed or disappeared; refresh Branches"),
        aw_git::Error::Limit(message) => Error::Limit(message),
        aw_git::Error::Unsupported(message) => Error::Denied(message),
        _ => Error::Unavailable(
            "commit unavailable in this checkout; check the revision and refresh Git",
        ),
    }
}

fn blob(snapshot: &Snapshot, id: &str, path: &str) -> Result<Value> {
    let text = snapshot.text(&relative(path)?).map_err(unavailable)?;
    Ok(
        json!({"kind":"blob","snapshot_id":id,"commit":snapshot.commit(),
        "path":path,"text":text,"read_only":true}),
    )
}

fn version(file: FileVersion) -> Value {
    json!({"text":file.text,"executable":file.executable})
}

fn tree(snapshot: &Snapshot, id: &str, path: &str) -> Result<Value> {
    let dir = (!path.is_empty()).then(|| relative(path)).transpose()?;
    let listing = snapshot.directory(dir.as_ref()).map_err(unavailable)?;
    let mut incomplete = listing.incomplete;
    let mut entries = Vec::new();
    for entry in listing.entries {
        // Escaped Git labels are never path identities. Unsupported names
        // stay out of the UTF-8 browser path namespace.
        let Ok(name) = std::str::from_utf8(entry.path.bytes()) else {
            incomplete = true;
            continue;
        };
        let child = if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}/{name}")
        };
        if !usable(&child) {
            incomplete = true;
            continue;
        }
        let kind = match entry.kind {
            EntryKind::Directory => "directory",
            EntryKind::File => "file",
            EntryKind::Symlink => "symlink",
            EntryKind::Submodule => "submodule",
        };
        entries.push(json!({"kind":kind,"path":child,"name":name}));
    }
    Ok(
        json!({"kind":"tree","snapshot_id":id,"commit":snapshot.commit(),"path":path,
        "entries":entries,"incomplete":incomplete,"moved":snapshot.tip_moved().ok()}),
    )
}

impl SurfaceHost {
    pub fn git_snapshot_if(
        &self,
        actor: &str,
        read: GitSnapshotRead,
        authorize: impl Fn() -> bool,
    ) -> Result<Value> {
        use GitSnapshotQuery::*;
        let mut inner = self.admit(actor, true, &authorize)?;
        let scope = &read.scope_id;
        self.check_scope(&inner, &read.source_id, scope)?;
        let repo = self.repo(&mut inner, scope)?;
        let result = match read.request {
            SnapshotTree { snapshot_id, path } => {
                tree(held(&inner, scope, &snapshot_id)?, &snapshot_id, &path)?
            }
            SnapshotFileSearch {
                snapshot_id,
                query,
                page,
            } => {
                let snapshot = held(&inner, scope, &snapshot_id)?;
                check_query(&query)?;
                let files = snapshot.search_files(&query, page).map_err(unavailable)?;
                let paths: Vec<_> = files
                    .paths
                    .iter()
                    .filter_map(|path| std::str::from_utf8(path.bytes()).ok())
                    .filter(|path| usable(path))
                    .collect();
                json!({"kind":"file_search","snapshot_id":snapshot_id,"commit":snapshot.commit(),
                    "query":query,"page":page,"paths":paths,"more":files.more,
                    "incomplete":files.incomplete || paths.len() != files.paths.len()})
            }
            SnapshotOverview {
                snapshot_id,
                commit,
                base,
                page,
            } => {
                let snapshot = held(&inner, scope, &snapshot_id)?;
                let mut result = json!({"kind":"overview","snapshot_id":snapshot_id,"commit":commit.to_ascii_lowercase(),
                    "read_only":true,"page":page,"page_size":OVERVIEW_PAGE});
                let (total, rows) = if let Some(base) = base {
                    let (from, to) = revisions(&inner, scope, &base, snapshot, &commit)?;
                    result["base"] = json!({"snapshot_id":base.snapshot_id,"commit":from.commit()});
                    to.changes_from(&from, page).map_err(unavailable)?
                } else {
                    let overview = snapshot
                        .commit_overview(&commit, page)
                        .map_err(unavailable)?;
                    result["details"] = json!(overview.details);
                    result["parent"] = json!(overview.parent);
                    result["merge"] = json!(overview.merge);
                    (overview.total, overview.entries)
                };
                let entries: Vec<_> = rows.into_iter().map(|row| {
                    let path = std::str::from_utf8(row.path.bytes()).ok()
                        .filter(|name| row.regular && usable(name));
                    match path {
                        Some(path) => json!({"status":row.status,"path":path}),
                        None => json!({"status":row.status,"path":null,"label":view_label(&row.path.label())}),
                    }
                }).collect();
                result["total"] = json!(total);
                result["entries"] = Value::Array(entries);
                result
            }
            SnapshotCommits {
                snapshot_id,
                page,
                query,
            } => {
                let snapshot = held(&inner, scope, &snapshot_id)?;
                if !query.is_empty() {
                    check_query(&query)?;
                }
                let history = snapshot.search_commits(&query, page).map_err(unavailable)?;
                let entries: Vec<_> = history
                    .entries
                    .into_iter()
                    .map(|row| {
                        json!({
                            "commit":row.commit,"subject":row.subject,"date":row.date
                        })
                    })
                    .collect();
                let mut result = json!({"kind":"commits","snapshot_id":snapshot_id,"commit":snapshot.commit(),
                    "page":page,"more":history.more,"entries":entries});
                if !query.is_empty() {
                    result["query"] = Value::String(query);
                }
                result
            }
            SnapshotHistory {
                snapshot_id,
                path,
                page,
            } => {
                let snapshot = held(&inner, scope, &snapshot_id)?;
                let history = snapshot
                    .file_history(&relative(&path)?, page)
                    .map_err(unavailable)?;
                let entries: Vec<_> = history.entries.into_iter().map(|row| json!({
                    "commit":row.commit,"subject":row.subject,"date":row.date,"status":row.status
                })).collect();
                json!({"kind":"history","snapshot_id":snapshot_id,"commit":snapshot.commit(),
                    "path":path,"page":page,"more":history.more,"entries":entries})
            }
            SnapshotChange {
                snapshot_id,
                commit,
                base,
                path,
            } => {
                let snapshot = held(&inner, scope, &snapshot_id)?;
                let mut result = json!({"kind":"change","snapshot_id":snapshot_id,"commit":commit.to_ascii_lowercase(),
                    "path":path,"read_only":true});
                let path = relative(&path)?;
                let (before, after) = if let Some(base) = base {
                    let (from, to) = revisions(&inner, scope, &base, snapshot, &commit)?;
                    result["base"] = json!({"snapshot_id":base.snapshot_id,"commit":from.commit()});
                    to.file_diff_from(&from, &path).map_err(unavailable)?
                } else {
                    let diff = snapshot.file_diff(&path, &commit).map_err(unavailable)?;
                    result["parent"] = json!(diff.parent);
                    result["merge"] = json!(diff.merge);
                    (diff.before, diff.after)
                };
                result["before"] = before.map(version).unwrap_or(Value::Null);
                result["after"] = after.map(version).unwrap_or(Value::Null);
                result
            }
            SnapshotBlob { snapshot_id, path } => {
                blob(held(&inner, scope, &snapshot_id)?, &snapshot_id, &path)?
            }
            SnapshotCommitBlob {
                snapshot_id,
                commit,
                path,
            } => {
                // One comparison read, not a new tab or another retained handle.
                let target = held(&inner, scope, &snapshot_id)?
                    .at_commit(&commit)
                    .map_err(unavailable)?;
                blob(&target, &snapshot_id, &path)?
            }
            query => {
                let snapshot = match query {
                    SnapshotHead {} => repo.snapshot(None),
                    SnapshotBranch {
                        inventory_id,
                        item_id,
                    } => {
                        let Selected::Branch(_, branch) =
                            Self::listed(&inner, scope, &inventory_id, &item_id)?
                        else {
                            return Err(Error::Invalid("select a listed branch"));
                        };
                        repo.snapshot(Some(&branch))
                    }
                    SnapshotCommit {
                        snapshot_id,
                        commit,
                    } => held(&inner, scope, &snapshot_id)?.at_commit(&commit),
                    SnapshotLatest { snapshot_id } => held(&inner, scope, &snapshot_id)?.latest(),
                    _ => unreachable!(),
                }
                .map_err(unavailable)?;
                let id = fresh("snapshot")?;
                let result = json!({"kind":"snapshot","snapshot_id":id,"commit":snapshot.commit(),
                    "tip":snapshot.tip(),"reference":view_label(snapshot.reference()),"recent":snapshot.recent().ok(),
                    "root":view_label(&repo.root().display().to_string()),"read_only":true});
                if inner.snapshots.len() == MAX_SNAPSHOTS {
                    inner.snapshots.pop_front();
                }
                inner.snapshots.push_back(Held {
                    id,
                    scope: scope.clone(),
                    snapshot,
                });
                result
            }
        };
        self.check_view_budget(scope, &result)?;
        self.repo(&mut inner, scope)?;
        if !authorize() {
            return Err(Error::Denied("surface authority expired"));
        }
        Ok(json!({"source_id":read.source_id,"scope_id":scope,"result":result}))
    }
}
