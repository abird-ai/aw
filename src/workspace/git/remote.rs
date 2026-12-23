//! Git projections carry owner-issued inventory/item/review IDs, never local paths.
use super::{Data, Grant, Item, Mode, Nav, Pending, Row};
use crate::workspace::remote::{identifier, ReadFailure, Reader};
use aw_surfaces::{GitMode, RemoteWorkspaceTargetErrorCode as Code, ViewRequest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub inventory_id: String,
    pub item: aw_surfaces::Item,
}

#[derive(Deserialize)]
pub(super) struct Inventory {
    inventory_id: String,
    context: String,
    #[serde(default)]
    root: String,
    mode: GitMode,
    items: Vec<aw_surfaces::Item>,
}

pub(super) struct ItemId {
    inventory: String,
    item: String,
}

// Keep the original owner IDs and a commitment to the exact displayed
// projection, not its plaintext, while the tab is suspended.
pub(super) struct Pin {
    pub source: ItemId,
    pub id: String,
    pub digest: [u8; 32],
    pub checked: Option<Instant>,
    pub pending: Option<Pending>,
    pub failure: Option<ReadFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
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
    pub(super) fn read(reader: &Reader, mode: Mode) -> Result<Self, ReadFailure> {
        let mode = mode_wire(mode);
        let inventory: Self =
            serde_json::from_value(reader.execute(ViewRequest::GitList { mode })?)
                .map_err(|_| "invalid remote Git inventory")?;
        if inventory.context != reader.scope_id() {
            return Err(ReadFailure::Read(
                Code::ScopeChanged,
                "remote Git inventory changed scope",
            ));
        }
        if inventory.mode != mode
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
                && !super::CHANGE_GROUPS
                    .iter()
                    .any(|g| item.group.as_deref() == Some(g.label()))
            {
                return Err("invalid remote Git change group".into());
            }
        }
        Ok(inventory)
    }

    pub(super) fn selection(&self, id: &ItemId) -> Option<Item> {
        if self.inventory_id != id.inventory {
            return None;
        }
        Some(Item::Remote(Selection {
            inventory_id: self.inventory_id.clone(),
            item: self.items.iter().find(|item| item.id == id.item)?.clone(),
        }))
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
            for group in super::CHANGE_GROUPS {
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
    fn decode(value: serde_json::Value) -> Result<(Self, [u8; 32]), ReadFailure> {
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
        let mut hash = Sha256::new();
        serde_json::to_writer(&mut hash, &review)
            .map_err(|_| "invalid remote Review projection")?;
        Ok((review, hash.finalize().into()))
    }
    pub(super) fn reread(
        reader: &Reader,
        id: String,
        expected: [u8; 32],
    ) -> Result<Data, ReadFailure> {
        let (review, digest) =
            Self::decode(reader.execute(ViewRequest::Review { review_id: id })?)?;
        if digest != expected {
            return Err(changed_review());
        }
        Ok(Data::RemoteReview(review, digest, None))
    }
}

pub(super) fn changed_review() -> ReadFailure {
    ReadFailure::Read(Code::ScopeChanged, "remote immutable Review changed")
}

pub(super) fn open(reader: &Reader, selection: &Selection) -> Result<Data, ReadFailure> {
    let value = reader.execute(ViewRequest::GitOpen {
        inventory_id: selection.inventory_id.clone(),
        item_id: selection.item.id.clone(),
    })?;
    if selection.item.kind == "worktree" {
        return reader
            .selected_worktree(&value)
            .map(|reader| Data::Grant(Grant::Remote(reader)));
    }
    let source = ItemId {
        inventory: selection.inventory_id.clone(),
        item: selection.item.id.clone(),
    };
    Review::decode(value).map(|(review, digest)| Data::RemoteReview(review, digest, Some(source)))
}

pub(super) fn stale(start: Instant) -> bool {
    start.elapsed() >= crate::workspace::REMOTE_VIEW_FRESHNESS
}

pub(super) fn at_publication(
    result: Result<Data, super::ReadError>,
    pending: Pending,
    reader: &Reader,
) -> Result<Data, super::ReadError> {
    if reader.expired() {
        Err(super::ReadError::Remote(ReadFailure::GrantExpired))
    } else if stale(pending.started) {
        Err(super::ReadError::Remote(ReadFailure::Stale))
    } else {
        result
    }
}

impl Pin {
    fn suspend(&mut self, failure: ReadFailure) {
        self.checked = None;
        self.pending = None;
        self.failure = Some(failure);
    }
}
impl Nav {
    pub(super) fn clear_remote_projection(&mut self) {
        self.remote_inventory = None;
        self.filter.clear();
        self.remembered.clear();
        self.collapsed.clear();
        self.selected = 0;
    }
    pub(super) fn hide_inventory(&mut self, failure: ReadFailure) {
        self.clear_remote_projection();
        self.loaded = true;
        self.notice = format!(
            "Remote Git unavailable: {}. {}",
            failure.message(),
            recovery(failure)
        );
    }
}
fn recovery(failure: ReadFailure) -> &'static str {
    if failure.retryable() {
        "Refresh to revalidate."
    } else {
        "Select a newly admitted view."
    }
}
impl super::Views {
    pub(in crate::workspace) fn fresh_navigator(
        &self,
        pane: aw_workspace::Id,
        context: &aw_workspace::GitContextId,
    ) -> Option<(&Reader, &str)> {
        let nav = self.panes.get(&pane)?;
        let access = nav.access.as_ref()?;
        let reader = access.remote()?;
        let (at, inventory) = nav.remote_inventory.as_ref()?;
        (nav.loaded
            && access.context_id() == context
            && access.is_valid()
            && !reader.expired()
            && !stale(*at))
        .then_some((reader, inventory.root.as_str()))
    }

    pub(in crate::workspace) fn fresh_review(&self, id: &str) -> Option<&Reader> {
        let checked = self.remote_pins.get(id)?.checked?;
        let access = self.review_access.get(id)?;
        let reader = access.remote()?;
        (access.is_valid() && !reader.expired() && !stale(checked) && self.reviews.contains_key(id))
            .then_some(reader)
    }

    pub(in crate::workspace) fn fresh_remote_label(
        &self,
        id: &aw_workspace::GitContextId,
    ) -> Option<String> {
        if !super::remote_id(&id.0) {
            return None;
        }
        let ready = self
            .panes
            .values()
            .any(|n| n.context_id.as_ref() == Some(id) && n.remote_inventory.is_some());
        ready.then(|| self.contexts.remote_label(id)).flatten()
    }
    pub(in crate::workspace) fn remote_review_status(&self, id: &str) -> String {
        self.remote_pins
            .get(id)
            .and_then(|p| p.failure)
            .map_or_else(
                || "Remote Review unavailable. Open a new remote Git view explicitly.".into(),
                |f| {
                    format!(
                        "Remote Review unavailable: {}. {}",
                        f.message(),
                        recovery(f)
                    )
                },
            )
    }
    pub(in crate::workspace) fn refresh_review(&mut self, id: &str) -> Result<(), String> {
        let pin = self
            .remote_pins
            .get(id)
            .ok_or("Remote Review unavailable; reopen explicitly")?;
        if pin.pending.is_some() {
            return Err("Review read still pending".into());
        }
        let access = self
            .review_access
            .get(id)
            .filter(|a| a.is_valid())
            .ok_or_else(|| self.remote_review_status(id))?
            .clone();
        let reader = access.remote().ok_or("Not a remote Review")?.clone();
        let raw = pin.id.clone();
        let digest = pin.digest;
        let origin = super::Origin {
            container: None,
            pane: 0,
            lifetime: self.lifetime.unwrap_or_default(),
        };
        let kind = super::ReplyKind::RetainedReview {
            id: id.to_owned(),
            access: access.clone(),
        };
        let pending = Pending::new(self.next_ticket()?);
        self.submit(pending.ticket, origin, kind, move || {
            if !access.is_valid() || stale(pending.started) {
                return Err(super::ReadError::Remote(ReadFailure::Stale));
            }
            reader
                .observe(|| Review::reread(&reader, raw, digest))
                .map_err(super::ReadError::Remote)
        })?;
        self.remote_pins.get_mut(id).expect("pin checked").pending = Some(pending);
        Ok(())
    }
    pub(super) fn accept_review(
        &mut self,
        ticket: u64,
        origin: super::Origin,
        id: &str,
        access: &super::Access,
        result: Result<Data, super::ReadError>,
    ) -> Option<super::Event> {
        let pin = self.remote_pins.get_mut(id)?;
        let pending = pin.pending?;
        if pending.ticket != ticket
            || self.lifetime != Some(origin.lifetime)
            || !self.review_access.get(id)?.same_binding(access)
        {
            return None;
        }
        pin.pending = None;
        let result = at_publication(result, pending, access.remote()?)
            .and_then(|data| match data {
                Data::RemoteReview(review, digest, None)
                    if digest == pin.digest && review.id == pin.id =>
                {
                    self.reviews
                        .entry(id.to_owned())
                        .or_insert_with(|| super::ReviewEntry::Remote(std::sync::Arc::new(review)));
                    pin.checked = Some(pending.started);
                    pin.failure = None;
                    self.revision = self.revision.wrapping_add(1);
                    Ok(())
                }
                _ => Err(super::ReadError::Remote(changed_review())),
            })
            .map_err(|error| {
                let failure = match error {
                    super::ReadError::Remote(f) => f,
                    _ => "remote Review reader failed".into(),
                };
                if failure.retryable() {
                    let pin = self.remote_pins.get_mut(id).expect("validated pin");
                    self.reviews.remove(id);
                    pin.suspend(failure);
                    self.revision = self.revision.wrapping_add(1);
                } else {
                    self.retire_remote(access.context_id(), failure);
                }
                self.remote_review_status(id)
            });
        Some(super::Event::ReviewChecked {
            review: id.into(),
            result,
        })
    }
    pub(super) fn retire_remote(
        &mut self,
        context: &aw_workspace::GitContextId,
        failure: ReadFailure,
    ) {
        let Some(access) = self.contexts.access(context) else {
            return;
        };
        let Some(source) = access.remote() else {
            return;
        };
        // Same target + source; scope denial is narrower than source replacement.
        let all_scopes = matches!(failure, ReadFailure::Read(Code::SourceChanged, _));
        let affected: Vec<_> = self
            .contexts
            .bindings
            .iter()
            .filter(|(_, a)| {
                a.remote().is_some_and(|r| {
                    r.same_source(source) && (all_scopes || r.scope_id() == source.scope_id())
                })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in affected {
            self.hide_context(&id, failure);
        }
    }
    fn hide_context(&mut self, context: &aw_workspace::GitContextId, failure: ReadFailure) {
        self.contexts.close(context);
        for (id, pin) in &mut self.remote_pins {
            if self
                .review_access
                .get(id)
                .is_some_and(|a| a.context_id() == context)
            {
                self.reviews.remove(id);
                pin.suspend(failure);
            }
        }
        for nav in self
            .panes
            .values_mut()
            .filter(|n| n.context_id.as_ref() == Some(context))
        {
            nav.access = self.contexts.access(context);
            nav.pending = None;
            nav.hide_inventory(failure);
        }
        self.revision = self.revision.wrapping_add(1);
    }
    pub(in crate::workspace) fn expire_remote(&mut self) -> bool {
        let before = self.revision;
        let expired: Vec<_> = self
            .contexts
            .bindings
            .iter()
            .filter(|(_, a)| a.remote().is_some_and(Reader::expired))
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            self.hide_context(&id, ReadFailure::GrantExpired);
        }
        for nav in self.panes.values_mut().filter(|nav| {
            nav.access
                .as_ref()
                .and_then(super::Access::remote)
                .is_some()
        }) {
            let timed_out = nav.pending.is_some_and(|p| stale(p.started));
            if timed_out {
                nav.pending = None;
            }
            if timed_out
                || nav
                    .remote_inventory
                    .as_ref()
                    .is_some_and(|(at, _)| stale(*at))
            {
                nav.hide_inventory(ReadFailure::Stale);
                self.revision = self.revision.wrapping_add(1);
            }
        }
        for (id, pin) in &mut self.remote_pins {
            let timed_out = pin.pending.is_some_and(|p| stale(p.started));
            if timed_out {
                pin.pending = None;
            }
            if timed_out || pin.checked.is_some_and(stale) {
                self.reviews.remove(id);
                pin.checked = None;
                pin.failure = Some(ReadFailure::Stale);
                self.revision = self.revision.wrapping_add(1);
            }
        }
        self.revision != before
    }
}
