//! Jump by the document's retained binding, never its title or current group.
use super::*;

enum Owner<'a> {
    Files(&'a ScopeId),
    Git(&'a GitContextId),
}

// A single, transient jump. A preview slot can be reused without a new tab ID.
pub(super) struct Return {
    pane: Id,
    tab: Id,
    target: Target,
    hidden: bool,
    maximized: bool,
}

impl Ui {
    pub(super) fn return_document(&self) -> Option<(Id, Id)> {
        let point = self.document_return.as_ref()?;
        if self.layout.focused != point.pane
            || self.layout.tabs.get(&point.tab)?.target != point.target
        {
            return None;
        }
        let remote = match &point.target {
            Target::File { scope_id, .. }
                if self.layout.files_scope_for(point.pane) == Some(scope_id) =>
            {
                self.file_scopes.access(scope_id)?;
                super::super::files::remote_scope(scope_id)
            }
            Target::Diff { review } => {
                let access = self.git.review_access(review)?;
                if self.layout.git_context_for(point.pane) != Some(access.context_id()) {
                    return None;
                }
                git::remote_id(review)
            }
            _ => return None,
        };
        if remote && !self.document_admitted(point.tab) {
            return None;
        }
        Some((self.layout.group_for(point.tab)?, point.tab))
    }

    fn document_admitted(&self, id: Id) -> bool {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        {
            self.remote_location(id).is_some()
        }
        #[cfg(not(all(feature = "net", feature = "surfaces")))]
        {
            let _ = id;
            false
        }
    }

    // Escape only changes focus. Never reopen, rebind or clear a filter.
    pub(super) fn preview_navigator(&self) -> Option<Id> {
        let group = self.layout.focused;
        let tab = self.layout.active(group)?;
        if tab.pinned || self.maximized {
            return None;
        }
        self.document_navigator(group)
    }

    // Require one matching binding inside the document's current container.
    pub(super) fn document_navigator(&self, group: Id) -> Option<Id> {
        let tab = self.layout.active(group)?;
        let container = self.layout.container(self.layout.container_for(group)?)?;
        let mut candidates = container.navigators.iter().copied().filter(|pane| {
            match (&tab.target, self.layout.panes.get(pane)) {
                (
                    Target::File { scope_id, .. },
                    Some(Pane::Navigator {
                        kind: Navigator::Files,
                    }),
                ) => self.layout.files_scope_for(*pane) == Some(scope_id),
                (
                    Target::Diff { review },
                    Some(Pane::Navigator {
                        kind: Navigator::Git,
                    }),
                ) => self.git.review_access(review).is_some_and(|access| {
                    self.layout.git_context_for(*pane) == Some(access.context_id())
                }),
                _ => false,
            }
        });
        let pane = candidates.next()?;
        candidates.next().is_none().then_some(pane)
    }

    pub(super) fn back_to_document(&mut self) -> bool {
        let Some((group, tab)) = self.return_document() else {
            self.notice = "Original document no longer available".into();
            return false;
        };
        let point = self.document_return.take().expect("verified return");
        self.chrome.leave_dashboard(group);
        self.apply(Action::Select { group, tab });
        if point.hidden {
            self.explorer_placement = ExplorerPlacement::Hidden;
        }
        self.maximized = point.maximized;
        self.notice.clear();
        true
    }

    fn reveal_pane(&mut self, owner: Owner<'_>) -> std::result::Result<Id, String> {
        let kind = match owner {
            Owner::Files(_) => Navigator::Files,
            Owner::Git(_) => Navigator::Git,
        };
        let beside = self.layout.focused;
        let current = self.layout.container_for(beside);
        // Prefer a live navigator, then a dormant binding (e.g. showing Sessions).
        let candidate = self
            .layout
            .panes
            .iter()
            .filter_map(|(&pane, slot)| {
                let Pane::Navigator { kind: shown } = slot else {
                    return None;
                };
                let id = self.layout.container_for(pane)?;
                let container = self.layout.container(id)?;
                let owns = match owner {
                    Owner::Files(scope) => container.files_scope.as_ref() == Some(scope),
                    Owner::Git(context) => container.git_contexts.get(&pane) == Some(context),
                };
                owns.then_some((*shown != kind, Some(id) != current, pane))
            })
            .min();

        let pane = if let Some((dormant, _, pane)) = candidate {
            if dormant {
                self.apply(Action::SetNavigator { pane, kind });
            }
            pane
        } else {
            // A pinned Diff can outlive its checkout's navigator. Give it a
            // separate pane instead of rebinding the newly selected checkout.
            self.apply(match owner {
                Owner::Files(scope) => Action::AddFiles {
                    beside,
                    side: Side::Right,
                    scope_id: scope.clone(),
                },
                Owner::Git(context) => Action::AddGit {
                    beside,
                    side: Side::Right,
                    context_id: context.clone(),
                },
            });
            self.layout.focused
        };
        match owner {
            Owner::Files(scope)
                if pane != beside && self.layout.files_scope_for(pane) == Some(scope) =>
            {
                Ok(pane)
            }
            Owner::Git(context) if self.layout.git_context_for(pane) == Some(context) => Ok(pane),
            _ => Err(self.notice.clone()),
        }
    }

    pub(super) fn reveal_document(
        &mut self,
        browser: &Browser,
        verb: &str,
    ) -> std::result::Result<(), String> {
        let tab = self
            .layout
            .active(self.layout.focused)
            .ok_or("Focus a file or Review first")?;
        let remote = match &tab.target {
            Target::File { scope_id, .. } => super::super::files::remote_scope(scope_id),
            Target::Diff { review } => git::remote_id(review),
            _ => false,
        };
        if remote && !self.document_admitted(tab.id) {
            return Err("Remote view unavailable · check access in Machines".into());
        }
        let tab_id = tab.id;
        let hidden = self.explorer_placement == ExplorerPlacement::Hidden;
        let maximized = self.maximized;
        let pane = match (verb, tab.target.clone()) {
            ("files-reveal", Target::File { scope_id, path }) => {
                self.file_token(&scope_id, None)
                    .map_err(|e| e.to_string())?;
                let pane = self.reveal_pane(Owner::Files(&scope_id))?;
                self.set_touched(pane, false);
                self.search_file_filter(browser, pane, "");
                let state = self.nav.entry((pane, Navigator::Files)).or_default();
                state.filter.clear();
                if state.display == NavDisplay::Tree {
                    for (i, _) in path.match_indices('/') {
                        if state.directories.contains_key(&path[..i]) {
                            state.expanded.insert(path[..i].into());
                        }
                    }
                }
                if !state.select_file(&path) {
                    // A palette result may never have had its ancestors listed.
                    // One bounded parent read suffices regardless of depth.
                    let parent = Self::parent_directory(&path);
                    self.request_listing(browser, pane, parent, Some(path))
                        .map_err(|e| e.to_string())?;
                }
                pane
            }
            ("git-reveal", Target::Diff { review }) => {
                let access = self
                    .git
                    .review_access(&review)
                    .ok_or("Review unavailable · reopen it from Git")?;
                let context = access.context_id();
                let pane = if remote {
                    // Switching a remote navigator back would require a new
                    // inventory, which cannot identify an old Review's row.
                    self.layout
                        .panes
                        .keys()
                        .copied()
                        .find(|&id| self.layout.git_context_for(id) == Some(context))
                        .ok_or("Original remote Git inventory unavailable")?
                } else {
                    self.reveal_pane(Owner::Git(context))?
                };
                self.git.reveal(pane, &review)?;
                self.clear_git_controls(pane);
                pane
            }
            _ => return Err("Focus the corresponding file or Review first".into()),
        };
        self.reveal_explorer();
        self.chrome.recents = None;
        self.apply(Action::Focus(pane));
        self.document_return = Some(Return {
            pane,
            tab: tab_id,
            target: self.layout.tabs[&tab_id].target.clone(),
            hidden,
            maximized,
        });
        self.notice.clear();
        Ok(())
    }
}

impl NavState {
    pub(super) fn select_file(&mut self, path: &str) -> bool {
        let Some(index) = Ui::file_rows(self).iter().position(|row| {
            matches!(&row.item, NavigatorItem::File(entry) if entry.kind == EntryKind::File && entry.path == path)
        }) else { return false };
        self.selected = index;
        true
    }
}
