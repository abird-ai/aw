//! Ephemeral, bounded observations for one local Workspace selection.
//! No file contents or authority. Readers must recheck current access.
use aw_tools::filesystem::direct::FileFact;
use aw_tools_adapter::{browse::MAX_OBSERVED_PATHS, native_filesystem::FileNode};
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

pub const HISTORY_LIMIT: usize = 32;

pub type Version = [u8; 32];

#[derive(Clone, Debug, Serialize)]
pub struct Touch {
    pub operation: &'static str,
    pub turn: u64,
    pub call: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<FileNode>,
    pub at: u64,
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub touch: Touch,
    pub before: Option<Version>,
    pub after: Version,
    pub mixed: bool,
    pub changed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Changed,
    Other,
    Unverified,
}

impl Edit {
    /// None means the checked bytes match the first observed preimage.
    pub fn compare(&self, current: Option<Version>) -> Option<Change> {
        match current {
            Some(version) if Some(version) == self.before => None,
            Some(version) if self.mixed || version != self.after => Some(Change::Other),
            Some(_) if self.before.is_some() => Some(Change::Changed),
            _ => Some(Change::Unverified),
        }
    }

    pub fn status(&self, current: Option<Version>) -> Option<&'static str> {
        self.compare(current).map(|change| match change {
            Change::Changed => "changed",
            Change::Other => "other",
            Change::Unverified => "unverified",
        })
    }
}

// Per-call endpoints are distinct from the aggregate working-set baseline.
// Replacement text stays in the original ToolRecord, never in this cache.
#[derive(Clone, Debug)]
pub struct Observation {
    pub touch: Touch,
    pub versions: Option<(Option<Version>, Version)>,
}

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub events: VecDeque<Observation>,
    pub omitted: bool,
}

pub(crate) fn guarded_file_path(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 4096
        && !value.starts_with('/')
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
        && value
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

#[derive(Clone, Debug, Default)]
pub struct Activity {
    pub(crate) touched: BTreeMap<String, Arc<Timeline>>,
    pub(crate) edits: BTreeMap<String, Edit>,
    pub incomplete: bool,
}

pub(crate) fn allowed(path: &str) -> bool {
    guarded_file_path(path)
        && !path
            .split('/')
            .any(|part| part.eq_ignore_ascii_case(".git"))
        && !path.contains([
            '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}',
        ])
}

impl Activity {
    pub fn record(&mut self, turn: u64, call: String, node: Option<FileNode>, fact: FileFact) {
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
            || self.touched.len() >= MAX_OBSERVED_PATHS && !self.touched.contains_key(&path)
            || call.len() > 512
        {
            self.incomplete = true;
            return;
        }
        let touch = Touch {
            operation,
            turn,
            call,
            node,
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

    pub fn edited_paths(&self) -> impl Iterator<Item = &str> {
        self.edits.keys().map(String::as_str)
    }

    pub fn edit(&self, path: &str) -> Option<&Edit> {
        self.edits.get(path)
    }

    pub fn paths(&self) -> impl Iterator<Item = (&str, &Timeline)> {
        self.touched
            .iter()
            .map(|(path, line)| (path.as_str(), line.as_ref()))
    }

    pub fn retain_public(&mut self, public: impl Fn(&str) -> bool) {
        self.touched.retain(|path, _| {
            if public(path) {
                true
            } else {
                self.incomplete = true;
                self.edits.remove(path);
                false
            }
        });
    }
}
