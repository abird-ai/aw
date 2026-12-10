//! Native Files projection of the shared remote view reader.
use super::{Content, Request};
use crate::workspace::remote::Reader;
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
fn entries(value: Value) -> Result<Vec<Entry>, String> {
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

pub(super) struct Files(pub(super) Reader);

impl Files {
    pub(super) fn label(&self) -> &str {
        self.0.label()
    }
    pub(super) fn read(&self, request: Request) -> Content {
        self.read_exact(request)
            .unwrap_or_else(Content::RemoteUnavailable)
    }
    fn read_exact(&self, request: Request) -> Result<Content, String> {
        let view = match &request {
            Request::List(path) => ViewRequest::Files { path: path.clone() },
            Request::Read(path) => ViewRequest::File { path: path.clone() },
            Request::Search { query, limit, .. } => ViewRequest::FileSearch {
                query: query.clone(),
                limit: *limit,
            },
        };
        let mut result = self.0.execute(view)?;
        if result["context"] != self.0.scope_id() {
            return Err("remote Files response changed scope".into());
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
                Ok(Content::File { path, text })
            }
            Request::Search { query, .. } if result["query"] == query => Ok(Content::Search {
                query,
                entries: entries(result["entries"].take())?,
            }),
            _ => Err("invalid exact remote Files reply".into()),
        }
    }
}
