//! Native Files projection of the shared remote view reader.
use super::{Content, Request};
use crate::workspace::remote::{ReadFailure, Reader};
use aw_surfaces::ViewRequest;
use aw_tools_adapter::browse::{Entry, EntryKind, Listing};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct WireEntry {
    name: String,
    path: String,
    kind: String,
}
fn entries(value: Value) -> Result<Vec<Entry>, ReadFailure> {
    let entries: Vec<WireEntry> =
        serde_json::from_value(value).map_err(|_| "invalid remote Files entries")?;
    if entries.len() > 4096 {
        return Err("remote Files entry limit exceeded".into());
    }
    entries
        .into_iter()
        .map(|entry| {
            if entry.name.is_empty()
                || entry.name.len() > 8192
                || entry.name.chars().any(char::is_control)
                || !aw_workspace::valid_relative(&entry.path)
            {
                return Err("invalid remote Files entry".into());
            }
            let kind = match entry.kind.as_str() {
                "directory" => EntryKind::Directory,
                "file" => EntryKind::File,
                "unsupported" => EntryKind::Unsupported,
                _ => return Err("invalid remote Files entry kind".into()),
            };
            Ok(Entry {
                name: entry.name,
                path: entry.path,
                kind,
            })
        })
        .collect()
}

pub(super) struct Files {
    pub(super) reader: Reader,
    // Listings, previews and pending work share one conservative scope epoch.
    // A later successful read must not extend older data in another slot.
    pub(super) started: std::sync::OnceLock<std::time::Instant>,
}
impl Files {
    pub(super) fn new(reader: Reader) -> Self {
        Self {
            reader,
            started: Default::default(),
        }
    }
    pub(super) fn failure(&self) -> Option<ReadFailure> {
        if self.reader.expired() {
            Some(ReadFailure::GrantExpired)
        } else if self
            .started
            .get()
            .is_some_and(|t| t.elapsed() >= super::super::REMOTE_VIEW_FRESHNESS)
        {
            Some(ReadFailure::Stale)
        } else {
            None
        }
    }
    pub(super) fn label(&self) -> String {
        self.reader.label()
    }
    pub(super) fn read(&self, request: Request) -> Content {
        self.reader
            .observe(|| self.read_exact(request))
            .unwrap_or_else(Content::RemoteUnavailable)
    }
    fn read_exact(&self, request: Request) -> Result<Content, ReadFailure> {
        let view = match &request {
            Request::List(path) => ViewRequest::Files { path: path.clone() },
            Request::Read(path) => ViewRequest::File { path: path.clone() },
            Request::Search { query, limit, .. } => ViewRequest::FileSearch {
                query: query.clone(),
                limit: *limit,
            },
        };
        let mut result = self.reader.execute(view)?;
        if result["context"] != self.reader.scope_id() {
            return Err(ReadFailure::Read(
                aw_surfaces::RemoteWorkspaceTargetErrorCode::ScopeChanged,
                "remote Files response changed scope",
            ));
        }
        match request {
            Request::List(path) if result["path"] == path => {
                let incomplete = result["incomplete"]
                    .as_bool()
                    .ok_or("invalid remote listing")?;
                Ok(Content::Directory(Listing {
                    path,
                    incomplete,
                    entries: entries(result["entries"].take())?,
                }))
            }
            Request::Read(path) if result["path"] == path && result["read_only"] == true => {
                let text = match result["text"].take() {
                    Value::String(text) => text,
                    _ => return Err("invalid remote file".into()),
                };
                Ok(Content::File {
                    path,
                    preview: super::Preview::new(text, None),
                })
            }
            Request::Search { query, .. } if result["query"] == query => Ok(Content::Search {
                query,
                entries: entries(result["entries"].take())?,
            }),
            _ => Err("invalid exact remote Files reply".into()),
        }
    }
}
