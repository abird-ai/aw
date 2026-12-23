//! One ephemeral projection across all groups. Labels never identify a target
//! and must not outlive the read checks that allowed their display.
use super::*;
use aw_workspace::Tab;
use std::borrow::Cow;

pub(super) type TabLabels = BTreeMap<Id, TabLabel>;

pub(super) struct TabLabel {
    title: String,
    pub hint: String,
    ordinal: Option<usize>,
    pub unavailable: bool,
}

impl TabLabel {
    pub fn text(&self, width: u16) -> String {
        let width = usize::from(width.min(48));
        let Some(ordinal) = self.ordinal else {
            return truncate_cells(&self.title, width);
        };
        // Keep a distinguishing suffix even when a long basename would
        // otherwise occupy the entire active tab or Recent row.
        let ordinal = ordinal.to_string();
        if width < 8 {
            return truncate_cells(&format!("{ordinal} {}", self.title), width);
        }
        let room = width - 3;
        let budget = room - self.title.width().min(room / 2);
        let hint = if self.hint.is_empty() {
            ordinal
        } else if self.hint.width() > budget {
            let n = budget.saturating_sub(ordinal.len() + 1);
            if n < 2 {
                ordinal
            } else {
                format!("{} {ordinal}", truncate_cells(&self.hint, n))
            }
        } else {
            self.hint.clone()
        };
        format!(
            "{} · {hint}",
            truncate_cells(&self.title, room - hint.width())
        )
    }
}

#[derive(Default)]
struct Origin<'a> {
    machine: Option<String>,
    root: Cow<'a, str>,
    directory: &'a str,
}

// Retain one component beyond the longest shared suffix, e.g. a/src vs b/src.
fn distinct_tail<'a>(path: &'a str, others: impl Iterator<Item = &'a str>) -> &'a str {
    let shared = others
        .filter(|p| *p != path)
        .map(|p| {
            path.rsplit('/')
                .zip(p.rsplit('/'))
                .take_while(|(a, b)| a == b)
                .count()
        })
        .max()
        .unwrap_or(0);
    path.rmatch_indices('/')
        .nth(shared)
        .map_or(path, |(i, _)| &path[i + 1..])
}

impl Origin<'_> {
    fn hint(&self, siblings: &[(Id, Self)]) -> String {
        let mut parts = Vec::new();
        if siblings.iter().any(|(_, o)| o.machine.is_some()) {
            parts.push(self.machine.as_deref().unwrap_or("local"));
        }
        let peers = || {
            siblings
                .iter()
                .map(|(_, o)| o)
                .filter(|o| o.machine == self.machine)
        };
        let folders = || peers().filter(|o| o.root == self.root);
        let different_dirs = folders().any(|o| o.directory != self.directory);
        if !self.root.is_empty()
            && (!different_dirs || !parts.is_empty() || peers().any(|o| o.root != self.root))
        {
            parts.push(distinct_tail(&self.root, peers().map(|o| o.root.as_ref())));
        }
        if different_dirs {
            parts.push(if self.directory.is_empty() {
                "."
            } else {
                distinct_tail(self.directory, folders().map(|o| o.directory))
            });
        }
        chrome::caption(&parts.join("/"), 1024)
    }
}

impl Ui {
    pub(super) fn tab_labels(&self) -> TabLabels {
        let mut labels = TabLabels::new();
        let mut groups = BTreeMap::<String, Vec<(Id, Origin)>>::new();
        for (&id, tab) in &self.layout.tabs {
            let (title, origin) = self.tab_title(tab);
            let title = chrome::caption(&title, 24);
            let document = matches!(
                tab.target,
                Target::File { .. } | Target::Diff { .. } | Target::AgentView { .. }
            );
            let unavailable = document && origin.is_none();
            if document {
                groups
                    .entry(title.clone())
                    .or_default()
                    .push((id, origin.unwrap_or_default()));
            }
            labels.insert(
                id,
                TabLabel {
                    title,
                    hint: String::new(),
                    ordinal: None,
                    unavailable,
                },
            );
        }
        for siblings in groups.values().filter(|group| group.len() > 1) {
            let hints: Vec<_> = siblings
                .iter()
                .map(|(_, origin)| origin.hint(siblings))
                .collect();
            for (i, (id, _)) in siblings.iter().enumerate() {
                let label = labels.get_mut(id).expect("projected tab");
                label.ordinal = Some(i + 1);
                if label.unavailable {
                    continue;
                }
                let hint = &hints[i];
                if !hint.is_empty() && hints.iter().filter(|other| *other == hint).count() > 1 {
                    label.hint = format!("{hint} {}", i + 1);
                } else {
                    label.hint.clone_from(hint);
                }
            }
        }
        labels
    }

    fn tab_title<'a>(&'a self, tab: &'a Tab) -> (String, Option<Origin<'a>>) {
        let mut origin = Origin::default();
        let remote = match &tab.target {
            Target::File { scope_id, .. } if crate::workspace::files::remote_scope(scope_id) => {
                Some("Remote File")
            }
            Target::Diff { review } if git::remote_id(review) => Some("Remote Review"),
            Target::AgentView {
                remote: Some(_), ..
            } => Some("Remote Agent view"),
            _ => None,
        };
        if let Some(fallback) = remote {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            let location = self.remote_location(tab.id);
            #[cfg(not(all(feature = "net", feature = "surfaces")))]
            let location: Option<(String, Option<&str>)> = None;
            let Some((machine, root)) = location else {
                return (fallback.into(), None);
            };
            origin.machine = Some(machine);
            origin.root = root.unwrap_or_default().trim_end_matches('/').into();
        }
        let title = match &tab.target {
            Target::Conversation => self
                .snapshot
                .session_title
                .as_deref()
                .map(|title| format!("Agent: {title}"))
                .unwrap_or_else(|| "Conversation".into()),
            Target::AgentView {
                session_id,
                branch_id,
                ..
            } => self
                .agent_views
                .get(&tab.id)
                .filter(|_| remote.is_some() || self.agent_view_fresh(tab.id))
                .and_then(|view| view.cache.as_ref())
                .map(|cache| format!("View: {}", cache.title))
                .unwrap_or_else(|| format!("View: {session_id} · {branch_id}")),
            Target::SessionTree => "Session tree".into(),
            Target::ContextFlow => "Context".into(),
            Target::Activity => "Activity".into(),
            Target::File { scope_id, path } => {
                if remote.is_none() {
                    let Some(root) = self.file_scopes.label(scope_id) else {
                        return ("File unavailable".into(), None);
                    };
                    origin.root = root.to_string_lossy();
                }
                let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
                origin.directory = dir;
                name.to_owned()
            }
            Target::Diff { review } => {
                let Some(entry) = self.git.reviews.get(review) else {
                    return ("Review unavailable".into(), None);
                };
                let display = entry.display();
                if remote.is_none() {
                    origin.root = display.root_label;
                }
                let (dir, name) = display
                    .path_label
                    .rsplit_once('/')
                    .unwrap_or(("", display.path_label));
                origin.directory = dir;
                format!("Diff: {name}")
            }
            Target::Terminal { terminal } => format!(
                "Terminal {}",
                terminal
                    .chars()
                    .rev()
                    .take(5)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            ),
            Target::Settings => "Settings".into(),
            Target::Help => "Help".into(),
        };
        (title, Some(origin))
    }
}
