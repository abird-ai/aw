//! Git projections carry owner-issued inventory/item/review IDs, never local paths.
use super::{Data, Grant, Item, Mode, Nav, Row};
use crate::workspace::remote::{identifier, Reader};
use aw_surfaces::{GitMode, ViewRequest};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub inventory_id: String,
    pub item: aw_surfaces::Item,
}

#[derive(Deserialize)]
pub(super) struct Inventory {
    inventory_id: String,
    context: String,
    mode: GitMode,
    items: Vec<aw_surfaces::Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Review {
    pub id: String,
    pub root: String,
    pub basis: String,
    #[serde(rename = "path")]
    pub path_label: String,
    pub lines: Vec<aw_git::ReviewLine>,
    #[serde(rename = "truncated")]
    pub truncated_display: bool,
    binary: bool,
    read_only: bool,
}

fn mode_wire(mode: Mode) -> GitMode {
    match mode {
        Mode::Changes => GitMode::Changes,
        Mode::Worktrees => GitMode::Worktrees,
        Mode::Branches => GitMode::Branches,
    }
}

impl Inventory {
    pub(super) fn read(reader: &Reader, mode: Mode) -> Result<Self, String> {
        let mode = mode_wire(mode);
        let inventory: Self =
            serde_json::from_value(reader.execute(ViewRequest::GitList { mode })?)
                .map_err(|_| "invalid remote Git inventory")?;
        if inventory.context != reader.scope_id()
            || inventory.mode != mode
            || !identifier(&inventory.inventory_id)
            || inventory.items.len() > 4096
        {
            return Err("invalid remote Git inventory binding".into());
        }
        let expected = match mode {
            GitMode::Changes => "change",
            GitMode::Worktrees => "worktree",
            GitMode::Branches => "branch",
        };
        let mut ids = BTreeSet::new();
        for item in &inventory.items {
            if !identifier(&item.id) || !ids.insert(&item.id) || item.kind != expected {
                return Err("invalid remote Git inventory item".into());
            }
            if mode == GitMode::Changes
                && ![
                    aw_git::ChangeGroup::Conflicts,
                    aw_git::ChangeGroup::Staged,
                    aw_git::ChangeGroup::Unstaged,
                    aw_git::ChangeGroup::Untracked,
                ]
                .iter()
                .any(|g| item.group.as_deref() == Some(g.label()))
            {
                return Err("invalid remote Git change group".into());
            }
        }
        Ok(inventory)
    }

    pub(super) fn rows(&self, nav: &Nav) -> Vec<Row> {
        if self.mode != mode_wire(nav.mode) {
            return Vec::new();
        }
        let query = nav.filter.to_lowercase();
        let mut rows = Vec::new();
        let item_row = |item: &aw_surfaces::Item| {
            Item::Remote(Selection {
                inventory_id: self.inventory_id.clone(),
                item: item.clone(),
            })
        };
        if self.mode == GitMode::Changes {
            for group in [
                aw_git::ChangeGroup::Conflicts,
                aw_git::ChangeGroup::Staged,
                aw_git::ChangeGroup::Unstaged,
                aw_git::ChangeGroup::Untracked,
            ] {
                let items = self.items.iter().filter(|item| {
                    item.group.as_deref() == Some(group.label())
                        && item.label.to_lowercase().contains(&query)
                });
                nav.change_rows(&mut rows, group, items, |item| super::ChangeRow {
                    path: aw_workspace::editor::display(&item.label),
                    status: item.status.clone().unwrap_or_default(),
                    old: None,
                    item: item_row(item),
                });
            }
        } else {
            for item in &self.items {
                let label = format!(
                    "{} {} {}",
                    item.status.as_deref().unwrap_or(""),
                    item.label,
                    item.path.as_deref().unwrap_or("")
                );
                if label.to_lowercase().contains(&query) {
                    rows.push(Row {
                        label: aw_workspace::editor::display(&label),
                        item: item_row(item),
                    });
                }
            }
        }
        rows
    }
}

impl Review {
    fn decode(value: serde_json::Value) -> Result<Self, String> {
        if value["kind"] != "review" {
            return Err("invalid remote Git Review reply".into());
        }
        let mut review: Self =
            serde_json::from_value(value).map_err(|_| "invalid remote Review projection")?;
        if !review.read_only || !identifier(&review.id) || review.lines.len() > 8192 {
            return Err("invalid remote Review identity or display limit".into());
        }
        review.root = aw_workspace::editor::display(&review.root);
        review.path_label = aw_workspace::editor::display(&review.path_label);
        review.basis = aw_workspace::editor::display(&review.basis);
        Ok(review)
    }
    pub(super) fn refresh(&self, reader: &Reader) -> Result<(), String> {
        let current = Self::decode(reader.execute(ViewRequest::Review {
            review_id: self.id.clone(),
        })?)?;
        if current != *self {
            return Err("remote immutable Review changed".into());
        }
        Ok(())
    }
}

pub(super) fn open(reader: &Reader, selection: &Selection) -> Result<Data, String> {
    let value = reader.execute(ViewRequest::GitOpen {
        inventory_id: selection.inventory_id.clone(),
        item_id: selection.item.id.clone(),
    })?;
    if selection.item.kind == "worktree" {
        return reader
            .selected_worktree(&value)
            .map(|reader| Data::Grant(Grant::Remote(reader)));
    }
    Review::decode(value).map(Data::RemoteReview)
}
