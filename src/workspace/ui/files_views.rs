//! Human Files capabilities and view lifetimes. Layout descriptors never grant roots.
use super::*;

impl Ui {
    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn expire_remote_documents(&mut self) -> bool {
        if self.remote_catalog.is_none() {
            return false;
        }
        let files = self.file_scopes.expired_remote();
        for (id, failure) in &files {
            self.retire_remote_files(id, *failure);
        }
        let git = self.git.expire_remote();
        if git {
            self.reconcile_git_views();
        }
        self.expire_remote_agents() || git || !files.is_empty() || self.center.machine_refresh_due()
    }
    // Propose the existing live binding only. Neither a human root nor a
    // branch comparison is authority to move the Agent.
    pub(super) fn can_start_here(&self, pane: Id) -> bool {
        let s = &self.snapshot;
        if !s.before_first_turn()
            || s.state_pending
            || s.fatal
            || s.working_directory != self.file_scopes.launch_root()
            || s.execution_site != "local"
            || s.agent_root.as_deref() != Some(self.file_scopes.launch_root())
            || s.agent_root_id != Some(self.file_scopes.launch().id)
        {
            return false;
        }
        match self.layout.panes.get(&pane) {
            Some(Pane::Navigator {
                kind: Navigator::Files,
            }) => {
                self.layout.files_scope_for(pane) == Some(&ScopeId::launch())
                    && self.file_scopes.label(&ScopeId::launch()) == s.agent_root.as_deref()
            }
            Some(Pane::Navigator {
                kind: Navigator::Git,
            }) => {
                self.git.panes.get(&pane).is_some_and(|nav| {
                    nav.mode == git::Mode::Changes
                        && nav.peek_info().is_none()
                        && nav.repo.as_ref().map(|repo| repo.root()) == s.agent_root.as_deref()
                }) && self
                    .layout
                    .git_context_for(pane)
                    .and_then(|id| self.git.contexts.label(id))
                    == s.agent_root.as_deref()
            }
            _ => false,
        }
    }

    pub(super) fn start_here(&mut self, pane: Id) {
        if !self.can_start_here(pane) {
            self.notice = "Browse only · start a draft in the Agent’s local launch folder".into();
            return;
        }
        let Some(files) = self.file_scopes.access(&ScopeId::launch()) else {
            return;
        };
        let git = self
            .layout
            .git_context_for(pane)
            .and_then(|id| self.git.contexts.access(id));
        let checkout = git.clone();
        let launch = self.file_scopes.launch().clone();
        let generation = self.layout_generation;
        let out = self.background_tx.clone();
        let reply = move |current| {
            let _ = out.blocking_send(UiBackgroundResult::StartHere {
                pane,
                generation,
                files,
                git,
                current,
            });
        };
        let failed = reply.clone();
        if let Err(error) = self.background.try_submit_with_panic(
            "launch folder",
            move || {
                reply(launch.is_current() && checkout.is_none_or(|g| g.validate_binding().is_ok()))
            },
            move || failed(false),
        ) {
            self.notice = error.to_string();
        }
    }

    pub(super) fn current_file_scope(&self) -> ScopeId {
        self.layout
            .active(self.layout.focused)
            .and_then(|tab| match &tab.target {
                Target::File { scope_id, .. } => Some(scope_id.clone()),
                _ => None,
            })
            .or_else(|| self.layout.files_scope_for(self.layout.focused).cloned())
            .unwrap_or_else(ScopeId::launch)
    }

    pub(super) fn file_scope_label(&self, scope_id: &ScopeId) -> String {
        if super::super::files::remote_scope(scope_id) {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            {
                if let Some(failure) = self.file_scopes.failures.get(scope_id) {
                    return format!(
                        "Remote Files unavailable: {}{}",
                        failure.message(),
                        if failure.retryable() {
                            " · refresh to retry"
                        } else {
                            ""
                        }
                    );
                }
                if let Some(label) = self.file_scopes.remote_label(scope_id) {
                    return aw_workspace::editor::display(&label);
                }
            }
            return "Remote Files unavailable".into();
        }
        self.file_scopes
            .label(scope_id)
            .map(|path| {
                let root = aw_workspace::editor::display(&path.display().to_string());
                let name = path
                    .file_name()
                    .map(|name| aw_workspace::editor::display(&name.to_string_lossy()));
                name.map_or_else(|| root.clone(), |name| format!("{name} · {root}"))
            })
            .unwrap_or_else(|| {
                self.layout
                    .scope_labels
                    .get(scope_id)
                    .map(|label| format!("{} [unavailable]", aw_workspace::editor::display(label)))
                    .unwrap_or_else(|| "unavailable folder".into())
            })
    }

    pub(super) fn file_token(
        &self,
        scope_id: &ScopeId,
        container: Option<Id>,
    ) -> Result<FileToken> {
        if self.file_epoch == u64::MAX {
            return Err(Error::Limit("Files request lifetime exhausted"));
        }
        let access = self.file_scopes.access(scope_id).ok_or_else(|| {
            if super::super::files::remote_scope(scope_id) {
                Error::Denied("Remote Files scope unavailable; open an admitted remote Files view explicitly.")
            } else {
                Error::Config(
                    "Folder unavailable. Focus its Files view and choose Reconnect Files folder…."
                        .into(),
                )
            }
        })?;
        Ok(FileToken {
            access,
            epoch: self.file_epoch,
            container,
        })
    }

    fn file_job_current(&self, job: &Job) -> bool {
        let Some(token) = job.token() else {
            return false;
        };
        if token.epoch != self.file_epoch
            || !token.access.is_valid()
            || !self
                .file_scopes
                .access(token.access.scope_id())
                .is_some_and(|access| access.same_binding(&token.access))
        {
            return false;
        }
        match job {
            Job::List { pane, .. } | Job::Search { pane: Some(pane), .. } => {
                matches!(self.layout.panes.get(pane), Some(Pane::Navigator { kind: Navigator::Files }))
                    && self.layout.files_scope_for(*pane) == Some(token.access.scope_id())
                    && self.layout.files_container_for(*pane) == token.container
            }
            Job::Read { tab, path, .. } => {
                self.layout.tabs.get(tab).is_some_and(|tab| matches!(&tab.target,
                    Target::File { scope_id, path: current } if scope_id == token.access.scope_id() && current == path))
                    && self.layout.group_for(*tab).and_then(|group| self.layout.container_for(group)) == token.container
            }
            Job::Search { pane: None, .. } => self.palette.is_some()
                && &self.palette_file_scope == token.access.scope_id()
                && self.palette_file_container == token.container,
            Job::Authorize { .. } => false,
        }
    }

    pub(super) fn reconcile_file_views(&mut self) {
        let mut bindings = BTreeMap::new();
        for (&pane, descriptor) in &self.layout.panes {
            let Pane::Navigator { kind } = descriptor else {
                continue;
            };
            let Some(container) = self.layout.container_for(pane) else {
                continue;
            };
            let Some(scope) = self
                .layout
                .files_container(container)
                .and_then(|c| c.files_scope.as_ref())
            else {
                continue;
            };
            let view = if *kind == Navigator::Files {
                FileView::Navigator
            } else if self.file_bindings.contains_key(&pane)
                && self.file_scopes.label(scope).is_some()
            {
                // The same local container remembers Files under Git and Sessions.
                // Visibility changes still fence work; parked panes cannot read.
                FileView::Parked
            } else {
                continue;
            };
            bindings.insert(pane, (scope.clone(), Some(container), view));
        }
        for (tab, descriptor) in &self.layout.tabs {
            if let Target::File { scope_id, path } = &descriptor.target {
                let container = self
                    .layout
                    .group_for(*tab)
                    .and_then(|group| self.layout.container_for(group));
                bindings.insert(
                    *tab,
                    (
                        scope_id.clone(),
                        container,
                        FileView::Document(path.clone()),
                    ),
                );
            }
        }
        if self.file_bindings != bindings {
            for (&pane, (scope, container, view)) in &self.file_bindings {
                if matches!(view, FileView::Document(_)) {
                    continue;
                }
                let key = (pane, Navigator::Files);
                match bindings.get(&pane) {
                    Some((next, owner, target)) if scope == next && container == owner => {
                        if *view == FileView::Navigator && *target == FileView::Parked {
                            if let Some(state) = self.nav.get_mut(&key) {
                                state.park_files();
                            }
                        }
                    }
                    _ => {
                        self.nav.remove(&key);
                    }
                }
            }
            let changed = bindings
                .iter()
                .filter_map(|(tab, binding)| {
                    let FileView::Document(_) = &binding.2 else {
                        return None;
                    };
                    let old = self.file_bindings.get(tab);
                    (old.is_some_and(|old| old.0 != binding.0 || old.2 != binding.2))
                        .then_some(*tab)
                })
                .collect::<Vec<_>>();
            self.invalidate_file_work();
            for tab in changed {
                self.discard_file_derived(tab);
            }
            self.file_bindings = bindings;
        }
        let live = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| match &tab.target {
                Target::File { scope_id, path } => {
                    Some(FileKey::new(scope_id.clone(), path.clone()))
                }
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let mut retained = live
            .iter()
            .map(|key| key.scope_id.clone())
            .collect::<BTreeSet<_>>();
        retained.extend(
            self.layout
                .containers
                .values()
                .filter_map(|container| container.files_scope.clone()),
        );
        let observed = self.snapshot.observations(&self.file_scopes).is_some();
        self.file_scopes.retain(&retained);
        if observed && self.snapshot.observations(&self.file_scopes).is_none() {
            self.retire_observation_rows();
        }
        for scope in &retained {
            if self.file_scopes.access(scope).is_none() {
                continue;
            }
            let mut label = self.file_scope_label(scope);
            if label.len() > MAX_SCOPE_LABEL_BYTES {
                let mut end = MAX_SCOPE_LABEL_BYTES - '…'.len_utf8();
                while !label.is_char_boundary(end) {
                    end -= 1;
                }
                label.truncate(end);
                label.push('…');
            }
            if self.layout.scope_labels.get(scope) != Some(&label) {
                match self.layout.apply(Action::SetScopeLabel {
                    scope_id: scope.clone(),
                    label,
                }) {
                    Ok(()) => self.layout_generation = self.layout_generation.wrapping_add(1),
                    Err(error) => self.notice = error.to_string(),
                }
            }
        }
        self.files.retain(|key, _| {
            live.contains(key) && self.file_scopes.access(&key.scope_id).is_some()
        });
        self.file_highlights
            .retain(|key, _| self.files.contains_key(key));
        let obsolete = self
            .jobs
            .iter()
            .filter_map(|(ticket, job)| {
                if job.token().is_some() && !self.file_job_current(job) {
                    Some(*ticket)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        for ticket in obsolete {
            if let Some(Job::Search { cancel, .. }) = self.jobs.remove(&ticket) {
                cancel.store(true, Ordering::Release);
            }
        }
    }

    /// One conservative UI lifetime fences the small, bounded Files work graph.
    /// Focus, tab selection, scrolling and geometry do not replace this lifetime.
    pub(super) fn invalidate_file_work(&mut self) {
        self.file_epoch = self.file_epoch.saturating_add(1);
        for job in self.jobs.values() {
            if let Job::Search { cancel, .. } = job {
                cancel.store(true, Ordering::Release);
            }
        }
        self.jobs.clear();
        for ((_, kind), nav) in &mut self.nav {
            if *kind == Navigator::Files {
                nav.pending = None;
                nav.search_pending = None;
            }
        }
        self.palette_file_pending = None;
        self.palette_file_query.clear();
        self.palette_file_results.clear();
        self.file_highlights.clear();
        self.file_find_dirty
            .retain(|tab| self.layout.tabs.contains_key(tab));
        let tabs = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| matches!(tab.target, Target::File { .. }).then_some(tab.id))
            .collect::<Vec<_>>();
        for tab in tabs {
            if let Some(cancel) = self.find_cancel.remove(&tab) {
                cancel.store(true, Ordering::Release);
                self.file_find_dirty.insert(tab);
            }
            self.find_generation.remove(&tab);
        }
        self.rendered.clear();
    }

    fn discard_file_derived(&mut self, tab: Id) {
        self.file_find_dirty.insert(tab);
        if let Some(find) = self.find.get_mut(&tab) {
            find.matches.clear();
            find.choosing = false;
        }
        self.discard_selection(tab);
    }

    pub(super) fn reset_file_lifetime(&mut self, rebound: Option<&ScopeId>) {
        self.document_return = None;
        // A restored layout can reuse pane IDs. A reconnect can reuse a path.
        // Retire both visible and parked state from the old binding.
        self.nav.retain(|(pane, kind), _| {
            *kind != Navigator::Files
                || rebound.is_some_and(|scope| {
                    self.file_bindings
                        .get(pane)
                        .is_some_and(|(current, _, _)| current != scope)
                })
        });
        // A Touched filter must not become a disk search on the new reader.
        if matches!(self.search.as_ref().map(|s| &s.target),
            Some(SearchTarget::Navigator { pane, kind: Navigator::Files })
                if !self.nav.contains_key(&(*pane, Navigator::Files)))
        {
            self.search = None;
        }
        self.invalidate_file_work();
        let tabs = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| matches!(tab.target, Target::File { .. }).then_some(tab.id))
            .collect::<Vec<_>>();
        for tab in tabs {
            self.discard_file_derived(tab);
        }
    }

    pub(super) fn file_reply_current(&self, job: &Job, access: Option<&Access>) -> bool {
        self.file_job_current(job)
            && access
                .zip(job.token())
                .is_some_and(|(access, token)| access.same_binding(&token.access))
    }

    pub(super) fn reconnect_file_scope(&self, pane: Id) -> Option<ScopeId> {
        self.layout
            .active(pane)
            .and_then(|tab| match &tab.target {
                Target::File { scope_id, .. } => Some(scope_id.clone()),
                _ => None,
            })
            .or_else(|| self.layout.files_scope_for(pane).cloned())
    }

    pub(super) fn authorize_files(
        &mut self,
        browser: &Browser,
        path: &str,
        reconnect: bool,
    ) -> bool {
        if path.is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
            self.notice = if reconnect {
                "files-reconnect FOLDER_PATH"
            } else {
                "files-open FOLDER_PATH"
            }
            .into();
            return false;
        }
        let beside = self.layout.focused;
        let scope = if reconnect {
            let Some(scope) = self.reconnect_file_scope(beside) else {
                self.notice =
                    "Focus a Files navigator or file before reconnecting its folder.".into();
                return false;
            };
            if super::super::files::remote_scope(&scope) {
                self.notice = "Remote Files scope cannot reconnect to a local folder; open a new remote Files view.".into();
                return false;
            }
            Some(scope)
        } else {
            None
        };
        let path = PathBuf::from(path);
        let path = if path.is_absolute() {
            path
        } else {
            self.root.join(path)
        };
        self.authorize_file_grant(scope, |ticket| browser.authorize(ticket, path))
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn authorize_remote_files(&mut self, browser: &Browser, id: &str) -> bool {
        let Some(selection) = self
            .remote_catalog
            .as_ref()
            .and_then(|catalog| catalog.select(id, crate::workspace::remote::Family::Files))
        else {
            self.notice = "Select an admitted remote Files target from the palette.".into();
            return false;
        };
        self.authorize_file_grant(None, |ticket| browser.authorize_remote(ticket, selection))
    }

    fn authorize_file_grant(
        &mut self,
        scope: Option<ScopeId>,
        submit: impl FnOnce(u64) -> Result<()>,
    ) -> bool {
        let beside = self.layout.focused;
        let reconnect = scope.is_some();
        if self
            .jobs
            .values()
            .any(|job| matches!(job, Job::Authorize { .. }))
        {
            self.notice = "A Files folder is already opening.".into();
            return false;
        }
        if self.jobs.len() >= 16 {
            self.notice = "Too many Files previews pending; retry shortly.".into();
            return false;
        }
        let Some(ticket) = self.ticket.checked_add(1) else {
            self.notice = "Files request IDs exhausted.".into();
            return false;
        };
        self.ticket = ticket;
        match submit(ticket) {
            Ok(()) => {
                let origin_tab = reconnect
                    .then(|| self.layout.active(beside).map(|tab| tab.id))
                    .flatten();
                self.jobs.insert(
                    ticket,
                    Job::Authorize {
                        beside,
                        reconnect: scope,
                        origin_tab,
                        epoch: self.file_epoch,
                    },
                );
                self.notice = "Opening read-only Files folder…".into();
                true
            }
            Err(error) => {
                self.notice = error.to_string();
                false
            }
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn retire_remote_files(
        &mut self,
        scope: &ScopeId,
        failure: super::super::remote::ReadFailure,
    ) {
        let retry = failure.retryable();
        if !super::super::files::remote_scope(scope)
            || !(if retry {
                self.file_scopes.suspend_remote(scope)
            } else {
                self.file_scopes.close(scope)
            })
        {
            return;
        }
        let obsolete = self
            .jobs
            .iter()
            .filter_map(|(id, job)| {
                job.token()
                    .filter(|token| token.access.scope_id() == scope)
                    .map(|_| *id)
            })
            .collect::<Vec<_>>();
        for id in obsolete {
            if let Some(Job::Search { cancel, .. }) = self.jobs.remove(&id) {
                cancel.store(true, Ordering::Release);
            }
        }
        let navigators = self
            .layout
            .panes
            .keys()
            .filter(|pane| self.layout.files_scope_for(**pane) == Some(scope))
            .copied()
            .collect::<Vec<_>>();
        for pane in navigators {
            self.nav.remove(&(pane, Navigator::Files));
        }
        self.files.retain(|key, _| &key.scope_id != scope);
        self.file_highlights.retain(|key, _| &key.scope_id != scope);
        let tabs = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| match &tab.target {
                Target::File { scope_id, .. } if scope_id == scope => Some(tab.id),
                _ => None,
            })
            .collect::<Vec<_>>();
        for tab in tabs {
            if let Some(cancel) = self.find_cancel.remove(&tab) {
                cancel.store(true, Ordering::Release);
            }
            self.find_generation.remove(&tab);
            self.rendered.remove(&tab);
            self.forget_find(tab);
            self.discard_file_derived(tab);
        }
        if &self.palette_file_scope == scope {
            self.palette_file_pending = None;
            self.palette_file_results.clear();
            self.palette_file_query.clear();
        }
        self.file_revision = self.file_revision.wrapping_add(1);
        if self
            .layout
            .apply(Action::SetScopeLabel {
                scope_id: scope.clone(),
                label: "Remote Files".into(),
            })
            .is_ok()
        {
            self.layout_generation = self.layout_generation.wrapping_add(1);
        }
        self.file_scopes.failures.insert(scope.clone(), failure);
        // A dormant File aging out must not erase feedback in the active view.
        if self.current_file_scope() != *scope {
            return;
        }
        self.notice = format!(
            "Remote Files unavailable: {}. {}",
            failure.message(),
            if retry {
                "Refresh to retry this scope."
            } else {
                "Select a newly admitted view."
            }
        );
    }

    // Compare only with the document's own Files pane, never a different
    // container's check of the same relative path. Pins keep their bytes.
    pub(super) fn file_check_note(&self, group: Id, tab: Id) -> Option<&'static str> {
        let active = self.layout.active(group).filter(|t| t.id == tab)?;
        let Target::File { scope_id, path } = &active.target else {
            return None;
        };
        let pane = self.document_navigator(group)?;
        let cursor = &self.nav.get(&(pane, Navigator::Files))?.touched;
        let activity = self.pane_activity(pane)?;
        let key = FileKey::new(scope_id.clone(), path.clone());
        cursor.preview_note(activity, path, self.files.get(&key)?.version)
    }

    pub(super) fn preview_changed(&mut self) {
        self.file_revision = self.file_revision.wrapping_add(1);
        // Activity can remain visible in a split without a new owner snapshot.
        self.rendered
            .retain(|_, view| view.target != Target::Activity);
    }

    pub(super) fn refresh_file(&mut self, browser: &Browser, key: FileKey) {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Err(error) = self.file_scopes.retry_remote(&key.scope_id) {
            self.notice = error.to_string();
            return;
        }
        self.invalidate_file_work();
        self.files.remove(&key);
        self.file_highlights.remove(&key);
        let tabs = self
            .layout
            .tabs
            .values()
            .filter(|tab| tab.target == key.target())
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        for tab in tabs {
            self.discard_file_derived(tab);
        }
        self.preview_changed();
        self.read_file_key(browser, key);
    }

    pub(super) fn refresh_files_navigator(&mut self, browser: &Browser, pane: Id, path: String) {
        #[cfg(target_os = "linux")]
        if let Some(state) = self.nav.get(&(pane, Navigator::Files)) {
            if state.touched.checking_edits() {
                return self.check_edits(pane);
            }
            if state.touched.active {
                // Refresh must not list a hidden directory behind Touched.
                self.notice = "Touched follows local prompts · c checks edits".into();
                return;
            }
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Some(scope) = self.layout.files_scope_for(pane) {
            if let Err(error) = self.file_scopes.retry_remote(scope) {
                self.notice = error.to_string();
                return;
            }
        }
        self.invalidate_file_work();
        self.list_files(browser, pane, path);
    }

    pub(super) fn refresh_file_find(&mut self, key: &FileKey) {
        let tabs = self
            .layout
            .tabs
            .values()
            .filter(|tab| tab.target == key.target())
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        for tab in tabs {
            self.file_find_dirty.remove(&tab);
            if let Some(find) = self.find.get(&tab) {
                if !find.query.is_empty() {
                    self.schedule_find(tab, key.target(), find.query.clone(), find.committed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use std::sync::atomic::AtomicU64;

    struct Roots {
        base: PathBuf,
        a: PathBuf,
        b: PathBuf,
    }
    impl Roots {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let base = std::env::temp_dir().join(format!(
                "aw-scoped-files-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&base).unwrap();
            let a = base.join("Alpha雪");
            let b = base.join("Betaλ");
            for (root, prefix) in [(&a, "ALPHA"), (&b, "BETA")] {
                std::fs::create_dir_all(root.join("src")).unwrap();
                std::fs::write(
                    root.join("src/lib.rs"),
                    (0..120)
                        .map(|row| format!("// {prefix} row {row}\n"))
                        .collect::<String>(),
                )
                .unwrap();
            }
            Self { base, a, b }
        }
    }
    impl Drop for Roots {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn fixture(roots: &Roots) -> (Ui, Browser) {
        let mut snapshot = super::super::render_tests::projection();
        snapshot.root = roots.a.display().to_string();
        snapshot.agent_root = Some(roots.a.clone());
        let mut ui = Ui::new(
            Workspace::default(),
            "draft 界 keep caret".into(),
            None,
            roots.a.clone(),
            snapshot,
            aw::config::UiConfig::default(),
        )
        .unwrap();
        ui.draft.left();
        ui.set_navigator(Navigator::Files);
        let browser = Browser::new(ui.background.clone());
        (ui, browser)
    }

    fn draw(ui: &mut Ui) -> String {
        let mut terminal = Terminal::new(TestBackend::new(220, 48)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    fn header(ui: &mut Ui, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        let row = u16::from(height >= 22);
        (0..width)
            .map(|x| terminal.backend().buffer()[(x, row)].symbol())
            .collect()
    }

    fn pump(ui: &mut Ui, browser: &mut Browser, mut ready: impl FnMut(&Ui) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            ui.visible_files(browser);
            while let Ok(reply) = browser.replies.try_recv() {
                ui.response(reply);
            }
            while let Ok(reply) = ui.background_rx.try_recv() {
                ui.apply_background_result(reply);
            }
            if ready(ui) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "Files background work did not settle: {}",
                ui.notice
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn next_reply(
        ticket: u64,
        ui: &mut Ui,
        browser: &mut Browser,
    ) -> super::super::super::files::Response {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Ok(reply) = browser.replies.try_recv() {
                if reply.ticket == ticket {
                    return reply;
                }
                ui.response(reply);
            }
            assert!(Instant::now() < deadline, "Files reply timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn open_second(
        ui: &mut Ui,
        browser: &mut Browser,
        root: &std::path::Path,
    ) -> (ScopeId, Id, Id) {
        assert!(ui.authorize_files(browser, root.to_str().unwrap(), false));
        let reply = next_reply(ui.ticket, ui, browser);
        ui.response(reply);
        let nav = ui.layout.focused;
        let scope = ui.layout.files_scope_for(nav).unwrap().clone();
        let group = ui.layout.files_group_for(nav).unwrap();
        (scope, nav, group)
    }

    #[test]
    fn scoped_files_real_browser_keeps_two_roots_state_focus_and_agent_independent() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        let agent = (
            ui.snapshot.agent_root.clone(),
            ui.snapshot.session.clone(),
            ui.snapshot.branch_id.clone(),
            ui.snapshot.generation,
            ui.snapshot.turns.clone(),
        );
        let nav_a = ui.layout.focused;
        let group_a = ui.group();
        ui.read_file(&browser, "src/lib.rs".into());
        assert_eq!(ui.layout.focused, nav_a);
        let tab_a = ui.layout.active(group_a).unwrap().id;
        let a = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        pump(&mut ui, &mut browser, |ui| ui.files.contains_key(&a));
        let (scope_b, nav_b, group_b) = open_second(&mut ui, &mut browser, &roots.b);
        ui.read_file(&browser, "src/lib.rs".into());
        let tab_b = ui.layout.active(group_b).unwrap().id;
        assert_eq!(ui.layout.focused, nav_b);
        let b = FileKey::new(scope_b.clone(), "src/lib.rs".into());
        pump(&mut ui, &mut browser, |ui| {
            ui.files.contains_key(&a) && ui.files.contains_key(&b)
        });
        assert!(ui.files[&a].text.contains("ALPHA") && !ui.files[&a].text.contains("BETA"));
        assert!(ui.files[&b].text.contains("BETA") && !ui.files[&b].text.contains("ALPHA"));
        let location = header(&mut ui, 54, 16);
        assert!(
            location.contains("View local")
                && location.contains("Betaλ")
                && location.contains("Agent local")
                && location.contains("Alpha雪"),
            "{location}"
        );
        ui.snapshot.execution_site = "builder".into();
        let location = header(&mut ui, 120, 30);
        assert!(
            location.contains("Agent tools: builder") && !location.contains("Alpha雪"),
            "{location}"
        );
        ui.snapshot.execution_site = "local".into();
        let frame = draw(&mut ui);
        assert!(
            frame.contains("lib.rs · Alpha雪") && frame.contains("lib.rs · Betaλ"),
            "{frame}"
        );
        let windows = ui.palette_items("!Betaλ");
        assert!(windows.iter().any(|item| item.label == "lib.rs · Betaλ" &&
            matches!(item.target, PaletteTarget::Window { group, tab } if group == group_b && tab == tab_b)));
        ui.scroll.get_mut(&tab_a).unwrap().scroll(17);
        assert_ne!(ui.scroll[&tab_a].offset(), ui.scroll[&tab_b].offset());
        ui.update_find(tab_a, "ALPHA row 70".into(), false);
        ui.update_find(tab_b, "BETA row 50".into(), false);
        pump(&mut ui, &mut browser, |ui| {
            ui.find
                .get(&tab_a)
                .is_some_and(|find| find.matches == vec![72])
                && ui
                    .find
                    .get(&tab_b)
                    .is_some_and(|find| find.matches == vec![52])
        });
        assert_eq!(ui.find[&tab_a].query, "ALPHA row 70");
        assert_eq!(ui.find[&tab_b].query, "BETA row 50");
        ui.apply(Action::Focus(group_b));
        ui.focus_explorer();
        assert_eq!(ui.layout.focused, nav_b);
        ui.focus_main();
        assert_eq!(ui.layout.focused, group_b);
        ui.apply(Action::SplitGroup {
            pane: group_b,
            side: Side::Below,
        });
        let split = ui.layout.focused;
        assert_eq!(ui.layout.files_scope_for(split), Some(&scope_b));
        ui.apply(Action::Pin {
            tab: tab_a,
            pinned: true,
        });
        ui.apply(Action::MoveTab {
            tab: tab_a,
            group: split,
        });
        assert_eq!(ui.layout.tabs[&tab_a].target, a.target());
        assert_eq!(ui.find[&tab_a].query, "ALPHA row 70");
        ui.explorer_placement = ExplorerPlacement::Hidden;
        ui.nav.entry((nav_a, Navigator::Files)).or_default().filter = "other".into();
        ui.nav.entry((nav_b, Navigator::Files)).or_default().filter = "beta".into();
        let choices = ui.palette_items(">reveal");
        assert_eq!(choices[0].label, "Reveal in Files");
        assert!(!choices.iter().any(|item| item.label == "Reveal in Git"));
        ui.reveal_document(&browser, "files-reveal").unwrap();
        assert_eq!(ui.layout.focused, nav_a);
        assert_ne!(ui.explorer_placement, ExplorerPlacement::Hidden);
        pump(&mut ui, &mut browser, |ui| {
            ui.nav[&(nav_a, Navigator::Files)].pending.is_none()
        });
        let state = &ui.nav[&(nav_a, Navigator::Files)];
        assert!(state.filter.is_empty());
        assert!(
            matches!(&Ui::file_rows(state)[state.selected].item, NavigatorItem::File(entry) if entry.path == a.path)
        );
        assert_eq!(ui.nav[&(nav_b, Navigator::Files)].filter, "beta");
        assert_eq!(ui.return_document(), Some((split, tab_a)));
        assert_eq!(
            ui.palette_items(">back to document")[0].label,
            "Back to Document"
        );
        let before = ui.scroll[&tab_a].offset();
        assert!(draw(&mut ui).contains("Back to document"));
        ui.activate_control(Control::BackDocument);
        assert_eq!(ui.layout.focused, split);
        assert_eq!(ui.explorer_placement, ExplorerPlacement::Hidden);
        assert_eq!(ui.layout.active(split).unwrap().id, tab_a);
        assert_eq!(ui.scroll[&tab_a].offset(), before);
        assert_eq!(ui.find[&tab_a].query, "ALPHA row 70");
        ui.apply(Action::Focus(nav_b));
        ui.open_file_preview_key(b.clone());
        assert_eq!(ui.layout.focused, nav_b);
        assert_eq!(ui.layout.active(split).unwrap().target, b.target());
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert_eq!(
            (
                ui.snapshot.agent_root.clone(),
                ui.snapshot.session.clone(),
                ui.snapshot.branch_id.clone(),
                ui.snapshot.generation
            ),
            (agent.0, agent.1, agent.2, agent.3)
        );
        assert!(Arc::ptr_eq(&ui.snapshot.turns, &agent.4));
        assert_eq!(ui.root, roots.a.canonicalize().unwrap());
        assert_eq!(ui.snapshot.pending_prompt, "");
        assert!(ui
            .layout
            .tabs
            .values()
            .any(|tab| matches!(tab.target, Target::Conversation)));
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn remote_routes(denied: Arc<AtomicBool>) -> Arc<crate::workspace::RemoteRoutes> {
        use aw_surfaces::{
            Command, RemoteWorkspaceTargetDescriptor, RemoteWorkspaceTargetError,
            RemoteWorkspaceTargetErrorCode, RemoteWorkspaceTargetRouter, ViewRequest,
        };
        use serde_json::{json, Value};

        struct Route(Arc<AtomicBool>);
        impl RemoteWorkspaceTargetRouter for Route {
            fn descriptors(&self) -> Vec<RemoteWorkspaceTargetDescriptor> {
                let files = RemoteWorkspaceTargetDescriptor {
                    id: "rwt_fixture".into(),
                    kind: "machine".into(),
                    label: "Remote fixture".into(),
                    files: true,
                    git: false,
                    agents: false,
                    expires_at: i64::MAX,
                };
                vec![
                    files.clone(),
                    RemoteWorkspaceTargetDescriptor {
                        id: "rwt_other".into(),
                        files: false,
                        git: true,
                        agents: true,
                        ..files.clone()
                    },
                    RemoteWorkspaceTargetDescriptor {
                        id: "rwt_expired".into(),
                        label: "Old target".into(),
                        expires_at: 0,
                        ..files
                    },
                ]
            }
            fn capabilities(
                &self,
                target: &str,
            ) -> std::result::Result<Value, RemoteWorkspaceTargetError> {
                if target == "rwt_other" {
                    return Err(RemoteWorkspaceTargetError {
                        code: RemoteWorkspaceTargetErrorCode::Unavailable,
                        message: "internal routing text",
                        source_id: None,
                        scope_id: None,
                    });
                }
                assert_eq!(target, "rwt_fixture");
                Ok(
                    json!({"source_id":"source","view_root":{"id":"scope","label":"Remote root"},
                    "files":true,"git_write":false,"terminals":false}),
                )
            }
            fn execute(
                &self,
                target: &str,
                command: Command,
            ) -> std::result::Result<Value, RemoteWorkspaceTargetError> {
                let Command::View {
                    source_id,
                    scope_id,
                    request,
                } = command
                else {
                    panic!("not a read-only view")
                };
                assert_eq!(source_id, "source");
                assert_eq!(scope_id, "scope");
                if target == "rwt_other" {
                    let ViewRequest::Agent {
                        store_id,
                        session_id,
                        branch_id,
                    } = request
                    else {
                        panic!("expected an exact Agent request");
                    };
                    return Ok(
                        json!({"source_id":source_id, "scope_id":scope_id, "result":{
                            "kind":"agent","store_id":store_id,"session_id":session_id,"branch_id":branch_id,
                            "title":"Build report","branch_name":"Feature","head":"commit","revision":1,
                            "turns":[],"omitted_turns":0,"needs_inspection":false,"read_only":true
                        }}),
                    );
                }
                assert_eq!(target, "rwt_fixture");
                if self.0.load(Ordering::Acquire) {
                    return Err(RemoteWorkspaceTargetError {
                        code: RemoteWorkspaceTargetErrorCode::Denied,
                        message: "revoked fixture grant",
                        source_id: Some(source_id),
                        scope_id: Some(scope_id),
                    });
                }
                let result = match request {
                    ViewRequest::Files { path } => {
                        json!({"path":path,"context":"scope","incomplete":false,
                        "entries":[{"name":"lib.rs","path":"src/lib.rs","kind":"file"}]})
                    }
                    ViewRequest::File { path } => {
                        json!({"path":path,"context":"scope","read_only":true,"text":"REMOTE ONLY"})
                    }
                    ViewRequest::FileSearch { query, .. } => {
                        json!({"query":query,"context":"scope","entries":[]})
                    }
                    _ => panic!("unexpected request"),
                };
                Ok(json!({"source_id":source_id,"scope_id":scope_id,"result":result}))
            }
        }

        Arc::new(crate::workspace::RemoteRoutes::new(Arc::new(Route(denied))))
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn remote_palette_inspection_returns_through_the_exact_tabs_to_the_draft() {
        use crate::workspace::remote::{AgentCatalog, Catalog};

        let roots = Roots::new();
        let (mut ui, _browser) = fixture(&roots);
        ui.remote_catalog = Some(Catalog::new(remote_routes(Arc::default())));
        ui.open(Target::Conversation);
        let group = ui.layout.focused;
        let origin = ui.layout.active(group).unwrap().id;
        let draft = ui.draft.clone();
        let branch = |name: &str| aw_store::WorkspaceAgentTarget {
            session_id: "session".into(),
            branch_id: name.into(),
            title: "Build report".into(),
            branch_name: name.into(),
        };
        ui.remote_agent_listing = Some(agent_views::Discovery {
            generation: 1,
            started: Instant::now(),
            listing: AgentCatalog {
                machine: "Remote fixture".into(),
                source: aw_workspace::RemoteAgentSource {
                    target_id: "rwt_other".into(),
                    source_id: "source".into(),
                    scope_id: "scope".into(),
                },
                store_id: "store".into(),
                targets: vec![branch("feature"), branch("release")],
            },
        });

        ui.open_palette();
        ui.palette.as_mut().unwrap().set(">Build report").unwrap();
        let choices = ui.palette_choices();
        let selection = "1:0";
        let action = format!("agent-remote-open {selection}");
        let index = choices
            .iter()
            .position(|item| matches!(&item.target, PaletteTarget::Command(cmd) if cmd == &action))
            .unwrap();
        let key = choices[index].key(&ui.snapshot);
        assert!(ui.palette_click(index, &key).is_some());
        assert!(ui.open_remote_agent(selection));
        let first = ui.layout.active(group).unwrap().id;
        assert!(!ui.input && first != origin);
        assert!(ui.open_remote_agent("1:1"));
        let second = ui.layout.active(group).unwrap().id;
        assert!(second != first && ui.notice.contains("Esc back"));
        assert!(!ui.open_remote_agent("0:0"));
        assert!(ui.notice.contains("selection expired"));
        assert_eq!(ui.layout.active(group).unwrap().id, second);

        assert!(ui.back_to_center_draft() && !ui.input);
        assert_eq!(ui.layout.active(group).unwrap().id, first);
        assert!(ui.back_to_center_draft() && ui.input);
        assert_eq!(ui.layout.focused, group);
        assert_eq!(ui.layout.active(group).unwrap().id, origin);
        assert_eq!(ui.draft, draft);
        assert!(ui.layout.tabs.contains_key(&first) && ui.layout.tabs.contains_key(&second));
        assert!(ui.remote_agent_pending.is_none());
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn machines_return_to_the_exact_read_only_agent_without_discovery() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        ui.remote_catalog = Some(crate::workspace::remote::Catalog::new(remote_routes(
            Arc::default(),
        )));
        let agent = Target::AgentView {
            store_id: "store".into(),
            session_id: "session".into(),
            branch_id: "feature".into(),
            remote: Some(aw_workspace::RemoteAgentSource {
                target_id: "rwt_other".into(),
                source_id: "source".into(),
                scope_id: "scope".into(),
            }),
        };
        ui.open(agent.clone());
        let group = ui.layout.focused;
        let tab = ui.layout.active(group).unwrap().id;
        draw(&mut ui);
        ui.schedule_agent_views();
        pump(&mut ui, &mut browser, |ui| ui.agent_view_fresh(tab));
        let generation = ui.agent_view_generation;
        ui.open(Target::Help);
        ui.show_center(center::Page::Machines);
        draw(&mut ui);
        ui.center.move_by(1);
        ui.center.cycle_view(false);
        assert!(!draw(&mut ui).contains("Enter Return"));
        ui.center.move_by(1);
        ui.center.cycle_view(false);
        let selected = draw(&mut ui);
        assert!(selected.contains("Build report") && selected.contains("Enter Return"));
        ui.open_machine_view(&browser);
        assert!(!ui.center.is_open());
        assert_eq!(ui.layout.focused, group);
        assert_eq!(ui.layout.active(group).unwrap().id, tab);
        assert_eq!(ui.layout.tabs[&tab].target, agent);
        let location = header(&mut ui, 120, 30);
        assert!(
            location.contains("Remote view: #2 · Remote fixture")
                && location.contains("Agent tools: local"),
            "{location}"
        );
        assert!(!location.contains("feature") && !location.contains("rwt_other"));
        assert!(ui.remote_agent_pending.is_none());
        assert_eq!(ui.agent_view_generation, generation);

        // Discovery on the same-name second machine is unavailable. It
        // must not substitute the first reader, the open pin or local rows.
        let draft = ui.draft.clone();
        let layout = ui.layout.clone();
        ui.show_center(center::Page::Machines);
        draw(&mut ui);
        ui.center.move_by(2);
        ui.center.cycle_view(true);
        draw(&mut ui);
        ui.open_machine_view(&browser);
        pump(&mut ui, &mut browser, |ui| {
            ui.remote_agent_pending.is_none()
        });
        let screen = draw(&mut ui);
        assert!(
            screen.contains("#2 · Remote fixture") && screen.contains("Listing unavailable"),
            "{screen}"
        );
        assert!(!screen.contains("Build report") && !screen.contains("internal routing text"));
        assert!(ui.remote_agent_listing().is_none());
        assert_eq!(ui.layout, layout);
        assert_eq!(ui.draft, draft);
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn remote_files_selection_and_denial_preserve_local_agent_and_preview() {
        use crate::workspace::remote::{Catalog, Family, Outcome};
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let denied = Arc::new(AtomicBool::new(false));
        let routes = remote_routes(denied.clone());
        ui.remote_catalog = Some(Catalog::new(routes.clone()));
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        let agent = (
            ui.snapshot.agent_root.clone(),
            ui.snapshot.session.clone(),
            ui.snapshot.branch_id.clone(),
            ui.snapshot.generation,
        );
        let turns = ui.snapshot.turns.clone();
        let local = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        ui.read_file(&browser, local.path.clone());
        pump(&mut ui, &mut browser, |ui| ui.files.contains_key(&local));
        ui.show_center(center::Page::Machines);
        let screen = draw(&mut ui);
        assert_eq!(screen.matches("Remote fixture").count(), 2);
        assert!(screen.contains("#1 · Remote fixture") && screen.contains("#2 · Remote fixture"));
        assert!(screen.contains("Grant expired"));
        let commands = ui
            .remote_surfaces()
            .map(|(_, _, cmd)| cmd)
            .collect::<Vec<_>>();
        assert_eq!(
            commands,
            [
                "files-remote rwt_fixture",
                "git-remote rwt_other",
                "agent-remote rwt_other"
            ]
        );
        let ticket = ui.ticket;
        ui.center.move_by(3);
        assert!(draw(&mut ui).contains("Reopen with a new grant"));
        ui.open_machine_view(&browser);
        assert!(ui.center.is_open() && ui.ticket == ticket);
        ui.center.move_by(-2);
        let details = draw(&mut ui);
        assert!(
            details.contains("Not checked")
                && details.contains("Not granted")
                && details.contains("left")
        );
        ui.center.cycle_view(true); // Files only, never another same-named grant.
        ui.open_machine_view(&browser);
        assert!(!ui.center.is_open());
        let reply = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.response(reply);
        let nav = ui.layout.focused;
        let scope = ui.current_file_scope();
        assert!(super::super::super::files::remote_scope(&scope));
        ui.open_palette();
        ui.sync_palette_file_search(&browser, "local session title");
        assert!(ui.palette_file_query.is_empty() && ui.palette_file_pending.is_none());
        ui.close_palette();
        let remote = FileKey::new(scope.clone(), local.path.clone());
        ui.read_file(&browser, remote.path.clone());
        pump(&mut ui, &mut browser, |ui| {
            ui.files.contains_key(&remote)
                && ui
                    .nav
                    .get(&(nav, Navigator::Files))
                    .is_some_and(|n| n.loaded)
        });
        assert_eq!(&*ui.files[&remote].text, "REMOTE ONLY");
        assert!(ui.files[&remote].version.is_none());
        assert!(ui.files[&local].text.contains("ALPHA"));
        assert!(!ui.authorize_files(&browser, roots.a.to_str().unwrap(), true));

        let catalog = ui.remote_catalog.as_ref().unwrap();
        assert_eq!(
            catalog
                .latest(&catalog.targets()[0], Family::Files)
                .unwrap()
                .outcome,
            Outcome::Read
        );
        let error = catalog
            .select("rwt_other", Family::Agents)
            .unwrap()
            .open()
            .err()
            .unwrap();
        assert!(error.contains("#2 · Remote fixture · Agents: Unavailable"));
        assert!(!error.contains("internal routing text"));

        // An inactive preview and its navigator are independent return targets.
        let group = ui.group();
        let tab = ui.layout.active(group).unwrap().id;
        let names = ui.tab_labels();
        assert_eq!(
            names[&tab].text(48),
            "lib.rs · #1 · Remote fixture/Remote root"
        );
        let local_tab = ui
            .layout
            .tabs
            .values()
            .find(|t| t.target == local.target())
            .unwrap();
        assert_eq!(names[&local_tab.id].text(48), "lib.rs · local/Alpha雪");
        assert_ne!(names[&tab].text(14), names[&local_tab.id].text(14));
        assert!(ui.palette_items("!Remote root").iter().any(|item| {
            matches!(item.target, PaletteTarget::Window { tab: id, .. } if id == tab)
                && item.description.contains("#1 · Remote fixture/Remote root")
        }));
        ui.apply(Action::Focus(group));
        ui.reveal_document(&browser, "files-reveal").unwrap();
        assert_eq!(ui.layout.focused, nav);
        let state = &ui.nav[&(nav, Navigator::Files)];
        assert!(
            matches!(&Ui::file_rows(state)[state.selected].item, NavigatorItem::File(entry) if entry.path == remote.path)
        );
        ui.nav.get_mut(&(nav, Navigator::Files)).unwrap().filter = "lib".into();
        ui.open(Target::Help);
        let layout = ui.layout.tabs.clone();
        let ticket = ui.ticket;
        ui.show_center(center::Page::Machines);
        draw(&mut ui);
        ui.center.move_by(1);
        ui.center.cycle_view(false);
        let selected = draw(&mut ui);
        assert!(selected.contains("src/lib.rs") && selected.contains("2 open"));
        assert!(selected.contains(&format!("↩ File {tab} · lib.rs")));
        ui.open_machine_view(&browser);
        assert!(!ui.center.is_open());
        assert_eq!(ui.layout.focused, group);
        assert_eq!(ui.layout.active(group).unwrap().id, tab);
        let location = header(&mut ui, 120, 30);
        assert!(
            location.contains("Remote view: #1 · Remote fixture · Remote root")
                && location.contains("Agent tools: local")
                && location.contains("Alpha雪"),
            "{location}"
        );
        let compact = header(&mut ui, 54, 16);
        assert!(
            compact.contains("View #1")
                && compact.contains("Remote ro")
                && compact.contains("Agent local")
                && compact.contains("Alpha雪"),
            "{compact}"
        );
        assert!(ui
            .hit_regions
            .iter()
            .any(|r| matches!(r.hit, Hit::Control(Control::MachineLocation))));
        ui.activate_control(Control::MachineLocation);
        assert!(draw(&mut ui).contains("src/lib.rs"));
        ui.center.cycle_view(false);
        assert!(draw(&mut ui).contains("↩ Folder"));
        ui.open_machine_view(&browser);
        ui.visible_files(&browser);
        assert_eq!(ui.layout.focused, nav);
        assert_eq!(ui.nav[&(nav, Navigator::Files)].filter, "lib");
        assert_eq!(ui.layout.tabs, layout);
        assert_eq!(ui.ticket, ticket);

        // Retained readers report into the next presentation, not the old UI.
        ui.remote_catalog = Some(Catalog::new(routes));
        ui.apply(Action::Focus(group));
        ui.reveal_document(&browser, "files-reveal").unwrap();
        ui.show_center(center::Page::Machines);
        draw(&mut ui);
        ui.center.move_by(1);
        ui.center.cycle_view(false);
        assert!(draw(&mut ui).contains("src/lib.rs"));

        assert_eq!(ui.return_document(), Some((group, tab)));
        // A new preview can reuse the same tab ID in the same group.
        let remote = FileKey::new(scope.clone(), "src/next.rs".into());
        ui.read_file_key(&browser, remote.clone());
        pump(&mut ui, &mut browser, |ui| ui.files.contains_key(&remote));
        assert_eq!(ui.layout.active(group).unwrap().id, tab);
        assert!(ui.return_document().is_none());
        ui.open_machine_view(&browser);
        assert!(ui.center.is_open() && ui.layout.focused == nav);
        assert!(draw(&mut ui).contains("View changed or expired"));
        ui.center.cycle_view(false);
        assert!(draw(&mut ui).contains("src/next.rs"));

        denied.store(true, Ordering::Release);
        ui.refresh_file(&browser, remote.clone());
        pump(&mut ui, &mut browser, |ui| {
            ui.file_scopes.access(&scope).is_none()
        });
        // Even before repaint, the old hit cannot restore a denied tab or reopen it.
        let ticket = ui.ticket;
        ui.open_machine_view(&browser);
        assert!(ui.center.is_open() && ui.ticket == ticket && ui.layout.focused == nav);
        let retired = draw(&mut ui);
        assert!(!retired.contains("↩ File") && !retired.contains("next.rs"));
        let windows = ui.palette_items("!");
        let unavailable = windows
            .iter()
            .find(|item| {
                matches!(item.target,
            PaletteTarget::Window { tab: id, .. } if id == tab)
            })
            .unwrap();
        assert_eq!(unavailable.label, "Remote File");
        assert_eq!(unavailable.description, "View unavailable");
        ui.apply(Action::Focus(group));
        assert!(ui.reveal_document(&browser, "files-reveal").is_err());
        assert_eq!((ui.layout.focused, ui.ticket), (group, ticket));
        ui.apply(Action::Focus(nav));
        assert!(!ui
            .palette_items("!next.rs")
            .iter()
            .any(|item| matches!(item.target, PaletteTarget::Window { tab: id, .. } if id == tab)));
        assert!(!ui.files.contains_key(&remote));
        assert!(!ui.file_highlights.contains_key(&remote));
        assert!(ui.files[&local].text.contains("ALPHA"));
        assert_eq!(ui.layout.files_scope_for(nav), Some(&scope));
        assert!(!ui.authorize_files(&browser, roots.a.to_str().unwrap(), true));
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert_eq!(
            (
                ui.snapshot.agent_root.clone(),
                ui.snapshot.session.clone(),
                ui.snapshot.branch_id.clone(),
                ui.snapshot.generation
            ),
            agent
        );
        assert!(Arc::ptr_eq(&ui.snapshot.turns, &turns));

        // Local Files must not reopen or silently replace the focused remote scope.
        ui.show_center(center::Page::Machines);
        draw(&mut ui);
        ui.center.move_by(1);
        let failed = draw(&mut ui);
        assert!(failed.contains("Access denied") && failed.contains("Check access"));
        assert!(!failed.contains("revoked fixture grant") && !failed.contains("REMOTE ONLY"));
        ui.center.move_by(1);
        ui.center.cycle_view(true);
        let other = draw(&mut ui);
        assert!(
            other.contains("Unavailable")
                && other.contains("Check the peer")
                && other.contains("Not checked")
        );
        assert!(!other.contains("Access denied") && !other.contains("internal routing text"));

        ui.center.move_by(-2);
        ui.center.cycle_view(true);
        ui.open_machine_view(&browser);
        assert_eq!(
            ui.layout.files_scope_for(ui.layout.focused),
            Some(&ScopeId::launch())
        );
        assert_eq!(ui.layout.files_scope_for(nav), Some(&scope));
        ui.apply(Action::Focus(nav));
        let location = header(&mut ui, 120, 30);
        assert!(
            location.contains("Remote unavailable") && !location.contains("Remote root"),
            "{location}"
        );
        assert!(!ui
            .hit_regions
            .iter()
            .any(|r| matches!(r.hit, Hit::Control(Control::MachineLocation))));
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
    }

    #[test]
    fn scoped_files_navigator_remembers_its_last_group_across_other_folders() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let nav_a = ui.layout.focused;
        let group_a1 = ui.group();
        let key_a = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        ui.read_file(&browser, key_a.path.clone());
        let tab_a1 = ui.layout.active(group_a1).unwrap().id;
        pump(&mut ui, &mut browser, |ui| ui.files.contains_key(&key_a));
        ui.apply(Action::SplitGroup {
            pane: group_a1,
            side: Side::Below,
        });
        let group_a2 = ui.layout.focused;
        ui.read_file(&browser, key_a.path.clone());
        let tab_a2 = ui.layout.active(group_a2).unwrap().id;
        draw(&mut ui);
        ui.update_find(tab_a2, "ALPHA row 70".into(), false);
        pump(&mut ui, &mut browser, |ui| {
            ui.find
                .get(&tab_a2)
                .is_some_and(|find| find.matches == vec![72])
        });
        ui.scroll.get_mut(&tab_a1).unwrap().scroll(7);
        ui.scroll.get_mut(&tab_a2).unwrap().scroll(17);
        let positions = (ui.scroll[&tab_a1].offset(), ui.scroll[&tab_a2].offset());
        let (_, _, group_b) = open_second(&mut ui, &mut browser, &roots.b);
        ui.read_file(&browser, "src/lib.rs".into());
        let key_b = match &ui.layout.active(group_b).unwrap().target {
            Target::File { scope_id, path } => FileKey::new(scope_id.clone(), path.clone()),
            _ => unreachable!(),
        };
        pump(&mut ui, &mut browser, |ui| {
            ui.files
                .get(&key_b)
                .is_some_and(|file| file.text.contains("BETA"))
        });
        let ids = ui.layout.tabs.keys().copied().collect::<Vec<_>>();
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        ui.apply(Action::Focus(group_a2));
        ui.apply(Action::Focus(group_b));
        ui.apply(Action::Focus(nav_a));
        ui.read_file(&browser, key_a.path.clone());
        assert_eq!(
            ui.layout.focused, nav_a,
            "preview preserves the invoking Explorer focus"
        );
        assert_eq!(
            ui.group(),
            group_a2,
            "each folder retains its last-used document group"
        );
        assert_eq!(ui.layout.active(group_a1).unwrap().id, tab_a1);
        assert_eq!(ui.layout.active(group_a2).unwrap().id, tab_a2);
        assert_eq!(ui.layout.tabs.keys().copied().collect::<Vec<_>>(), ids);
        assert_eq!(
            (ui.scroll[&tab_a1].offset(), ui.scroll[&tab_a2].offset()),
            positions
        );
        assert_eq!(ui.find[&tab_a2].query, "ALPHA row 70");
        assert_eq!(ui.find[&tab_a2].matches, vec![72]);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        let saved = ui.layout.clone();
        ui.apply_background_result(UiBackgroundResult::Layout {
            base_generation: ui.layout_generation,
            result: Ok(Some(saved)),
        });
        assert_eq!(
            ui.group(),
            group_a1,
            "restored layouts start with their own placement, without an old remembered group"
        );
        ui.apply(Action::Focus(group_a2));
        ui.apply(Action::Focus(nav_a));
        assert_eq!(ui.group(), group_a2);
        ui.apply(Action::ClosePane(group_a2));
        ui.apply(Action::Focus(nav_a));
        assert_eq!(ui.group(), group_a1, "closed document groups are pruned");
    }

    #[test]
    fn scoped_files_close_restore_rejects_actual_read_and_search_replies() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let nav = ui.layout.focused;
        let group = ui.group();
        ui.read_file(&browser, "src/lib.rs".into());
        let tab = ui.layout.active(group).unwrap().id;
        let old_read = next_reply(ui.ticket, &mut ui, &mut browser);
        let saved = ui.layout.clone();
        ui.apply(Action::CloseTab { group, tab });
        ui.apply_background_result(UiBackgroundResult::Layout {
            base_generation: ui.layout_generation,
            result: Ok(Some(saved)),
        });
        let epoch = ui.file_epoch;
        ui.response(old_read);
        assert!(
            ui.files.is_empty(),
            "a restored ID cannot admit the prior view's read"
        );
        ui.apply(Action::Focus(nav));
        ui.nav.entry((nav, Navigator::Files)).or_default().filter = "lib".into();
        ui.search_file_filter(&browser, nav, "lib");
        let search = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.response(search);
        ui.set_navigator(Navigator::Git);
        ui.set_navigator(Navigator::Files);
        let parked = &ui.nav[&(nav, Navigator::Files)];
        assert_eq!(parked.filter, "lib");
        assert!(parked.search_results.iter().any(|e| e.path == "src/lib.rs"));
        ui.nav.get_mut(&(nav, Navigator::Files)).unwrap().filter = "src".into();
        ui.search_file_filter(&browser, nav, "src");
        let old_search = next_reply(ui.ticket, &mut ui, &mut browser);
        let saved = ui.layout.clone();
        ui.apply(Action::SetNavigator {
            pane: nav,
            kind: Navigator::Sessions,
        });
        ui.apply_background_result(UiBackgroundResult::Layout {
            base_generation: ui.layout_generation,
            result: Ok(Some(saved)),
        });
        assert!(ui.file_epoch > epoch);
        ui.response(old_search);
        assert!(ui
            .nav
            .get(&(nav, Navigator::Files))
            .is_none_or(|nav| nav.search_results.is_empty() && nav.filter.is_empty()));
        let key = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        pump(&mut ui, &mut browser, |ui| {
            ui.files
                .get(&key)
                .is_some_and(|file| file.text.contains("ALPHA"))
        });
    }

    #[test]
    fn scoped_files_explicit_reconnect_rejects_actual_old_read_search_and_highlight() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let (scope, nav, group) = open_second(&mut ui, &mut browser, &roots.b);
        ui.read_file(&browser, "src/lib.rs".into());
        let key = FileKey::new(scope.clone(), "src/lib.rs".into());
        let tab = ui.layout.active(group).unwrap().id;
        pump(&mut ui, &mut browser, |ui| ui.files.contains_key(&key));
        ui.schedule_file_highlight(&key);
        let generation = ui.file_highlights[&key].generation;
        let deadline = Instant::now() + Duration::from_secs(8);
        let old_highlight = loop {
            if let Ok(reply) = ui.background_rx.try_recv() {
                if matches!(&reply, UiBackgroundResult::Highlight { target: HighlightTarget::File(current), generation: g, .. } if current == &key && *g == generation)
                {
                    break reply;
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        ui.files.remove(&key);
        ui.read_file(&browser, "src/lib.rs".into());
        let old_read = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.nav.entry((nav, Navigator::Files)).or_default().filter = "lib".into();
        ui.search_file_filter(&browser, nav, "lib");
        let old_search = next_reply(ui.ticket, &mut ui, &mut browser);
        let old_access = ui.file_scopes.access(&scope).unwrap();
        ui.apply(Action::Focus(nav));
        assert!(ui.authorize_files(&browser, roots.a.to_str().unwrap(), true));
        let grant = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.toggle_touched(nav);
        ui.start_search();
        assert!(ui.search.is_some());
        ui.response(grant);
        assert!(!old_access.is_valid());
        let ticket = ui.ticket;
        ui.paste_search("lib", &browser);
        assert!(ui.search.is_none());
        assert_eq!(ui.ticket, ticket, "no filter replay on the new root");
        ui.response(old_read);
        ui.response(old_search);
        ui.apply_background_result(old_highlight);
        assert!(!ui.files.contains_key(&key));
        assert!(!ui.file_highlights.contains_key(&key));
        assert!(ui
            .nav
            .get(&(nav, Navigator::Files))
            .is_none_or(|nav| nav.search_results.is_empty()));
        pump(&mut ui, &mut browser, |ui| {
            ui.files
                .get(&key)
                .is_some_and(|file| file.text.contains("ALPHA"))
        });
        assert!(!ui.files[&key].text.contains("BETA"));
        assert_eq!(ui.layout.tabs[&tab].target, key.target());
        assert_eq!(ui.snapshot.agent_root, Some(roots.a.clone()));
    }

    #[test]
    fn scoped_files_root_open_is_fenced_and_does_not_steal_changed_focus() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let origin = ui.layout.focused;
        let group = ui.group();
        assert!(ui.authorize_files(&browser, roots.b.to_str().unwrap(), false));
        let reply = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.apply(Action::Focus(group));
        ui.input = true;
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        ui.response(reply);
        assert_eq!(ui.layout.focused, group);
        assert!(
            ui.input,
            "a completed folder open cannot take the invoking composer input"
        );
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        ui.apply(Action::Focus(origin));
        assert!(ui.authorize_files(&browser, roots.b.to_str().unwrap(), false));
        let late = next_reply(ui.ticket, &mut ui, &mut browser);
        let saved = ui.layout.clone();
        let containers = saved.containers.len();
        ui.apply(Action::ClosePane(origin));
        ui.apply_background_result(UiBackgroundResult::Layout {
            base_generation: ui.layout_generation,
            result: Ok(Some(saved)),
        });
        ui.response(late);
        assert_eq!(ui.layout.containers.len(), containers);
    }

    #[test]
    fn scoped_files_saved_unknown_root_requires_explicit_reconnect() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let unknown = ScopeId("saved-external-root".into());
        ui.apply(Action::AddFiles {
            beside: ui.group(),
            side: Side::Right,
            scope_id: unknown.clone(),
        });
        let nav = ui.layout.focused;
        let group = ui.group();
        ui.read_file(&browser, "src/lib.rs".into());
        let key = FileKey::new(unknown.clone(), "src/lib.rs".into());
        assert!(!ui.files.contains_key(&key));
        assert!(ui.jobs.is_empty());
        assert!(draw(&mut ui).contains("Folder unavailable"));
        assert!(ui.authorize_files(&browser, roots.b.to_str().unwrap(), true));
        let grant = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.response(grant);
        pump(&mut ui, &mut browser, |ui| {
            ui.files
                .get(&key)
                .is_some_and(|file| file.text.contains("BETA"))
        });
        assert_eq!(ui.layout.focused, nav);
        assert_eq!(ui.layout.active(group).unwrap().target, key.target());
        assert_eq!(ui.snapshot.agent_root, Some(roots.a.clone()));
    }

    #[test]
    fn scoped_files_saved_label_and_moved_file_reconnect_use_the_files_own_scope() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let group_a = ui.group();
        let (scope, nav, group_b) = open_second(&mut ui, &mut browser, &roots.b);
        ui.read_file(&browser, "src/lib.rs".into());
        let tab = ui.layout.active(group_b).unwrap().id;
        ui.apply(Action::Pin { tab, pinned: true });
        ui.apply(Action::MoveTab {
            tab,
            group: group_a,
        });
        ui.apply(Action::ClosePane(nav));
        ui.apply(Action::ClosePane(group_b));
        assert_eq!(ui.layout.files_scope_for(group_a), Some(&ScopeId::launch()));
        assert!(ui.layout.scope_labels[&scope].contains("Betaλ"));
        let mut restored = Ui::new(
            ui.layout.clone(),
            ui.draft.text().to_owned(),
            None,
            roots.a.clone(),
            ui.snapshot.clone(),
            aw::config::UiConfig::default(),
        )
        .unwrap();
        restored.apply(Action::Focus(group_a));
        assert!(restored.file_scopes.access(&scope).is_none());
        assert!(restored.file_scope_label(&scope).contains("Betaλ"));
        assert!(restored.file_scope_label(&scope).contains("unavailable"));
        let mut browser = Browser::new(restored.background.clone());
        assert!(restored.reveal_document(&browser, "files-reveal").is_err());
        assert_eq!(restored.layout.focused, group_a);
        assert!(restored.authorize_files(&browser, roots.b.to_str().unwrap(), true));
        let reply = next_reply(restored.ticket, &mut restored, &mut browser);
        restored.response(reply);
        assert!(restored.file_scopes.access(&scope).is_some());
        assert_eq!(
            restored.file_scopes.label(&ScopeId::launch()),
            Some(roots.a.as_path())
        );
        let key = FileKey::new(scope, "src/lib.rs".into());
        pump(&mut restored, &mut browser, |ui| {
            ui.files
                .get(&key)
                .is_some_and(|file| file.text.contains("BETA"))
        });
        assert_eq!(restored.layout.tabs[&tab].target, key.target());
        restored.reveal_document(&browser, "files-reveal").unwrap();
        let pane = restored.layout.focused;
        assert_eq!(restored.layout.files_scope_for(pane), Some(&key.scope_id));
        // A newer navigation must win over the delayed Reveal.
        let held = next_reply(restored.ticket, &mut restored, &mut browser);
        restored.list_files(&browser, pane, String::new());
        let newer = next_reply(restored.ticket, &mut restored, &mut browser);
        restored.response(newer);
        restored.response(held);
        let state = &restored.nav[&(pane, Navigator::Files)];
        assert!(state.directory.is_empty());
        assert_eq!(state.entries[state.selected].path, "src");
        assert_eq!(restored.snapshot.agent_root, Some(roots.a.clone()));
    }

    #[test]
    fn scoped_files_explicit_refresh_rejects_an_actual_older_read() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let key = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        ui.read_file(&browser, key.path.clone());
        let old = next_reply(ui.ticket, &mut ui, &mut browser);
        let group = ui.group();
        ui.apply(Action::Focus(group));
        std::fs::write(roots.a.join(&key.path), "// FRESH refresh only\n").unwrap();
        ui.refresh_file(&browser, key.clone());
        let fresh_ticket = ui.ticket;
        ui.response(old);
        assert!(
            !ui.files.contains_key(&key),
            "explicit refresh must fence the earlier read"
        );
        let fresh = next_reply(fresh_ticket, &mut ui, &mut browser);
        ui.response(fresh);
        assert!(ui.files[&key].text.contains("FRESH refresh only"));
        assert!(!ui.files[&key].text.contains("ALPHA"));
    }

    #[test]
    fn scoped_files_explicit_refresh_rejects_an_actual_older_directory_listing() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let nav = ui.layout.focused;
        ui.list_files(&browser, nav, String::new());
        let old = next_reply(ui.ticket, &mut ui, &mut browser);
        std::fs::write(roots.a.join("new-after-refresh.rs"), "new bytes").unwrap();
        ui.refresh_files_navigator(&browser, nav, String::new());
        let fresh_ticket = ui.ticket;
        ui.response(old);
        assert_eq!(ui.nav[&(nav, Navigator::Files)].pending, Some(fresh_ticket));
        let fresh = next_reply(fresh_ticket, &mut ui, &mut browser);
        ui.response(fresh);
        assert!(ui.nav[&(nav, Navigator::Files)].directories[""]
            .iter()
            .any(|entry| entry.path == "new-after-refresh.rs"));
    }

    #[test]
    fn scoped_files_reconnect_invalidates_palette_results_and_reissues_the_same_query() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        std::fs::write(roots.a.join("old-only.rs"), "old bytes").unwrap();
        std::fs::write(roots.b.join("new-only.rs"), "new bytes").unwrap();
        let (scope, _, _) = open_second(&mut ui, &mut browser, &roots.a);
        assert!(ui.authorize_files(&browser, roots.b.to_str().unwrap(), true));
        let grant = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.open_palette();
        ui.palette.as_mut().unwrap().set("@only").unwrap();
        ui.sync_palette_file_search(&browser, "@only");
        let old_search = next_reply(ui.ticket, &mut ui, &mut browser);
        ui.response(old_search);
        assert!(ui
            .palette_file_results
            .iter()
            .any(|entry| entry.path == "old-only.rs"));
        ui.response(grant);
        assert!(
            ui.palette_file_results.is_empty(),
            "old-root names cannot survive reconnect"
        );
        assert_eq!(ui.palette_file_scope, scope);
        pump(&mut ui, &mut browser, |ui| {
            ui.palette_file_results
                .iter()
                .any(|entry| entry.path == "new-only.rs")
        });
        assert!(!ui
            .palette_file_results
            .iter()
            .any(|entry| entry.path == "old-only.rs"));
        assert_eq!(ui.palette.as_ref().unwrap().text(), "@only");
    }

    #[cfg(unix)]
    #[test]
    fn start_here_rechecks_the_pinned_folder_before_focusing_a_draft() {
        let roots = Roots::new();
        let (mut ui, mut browser) = fixture(&roots);
        let pane = ui.layout.focused;
        ui.snapshot.working_directory = roots.a.clone();
        ui.snapshot.agent_root_id = Some(ui.file_scopes.launch().id);
        assert!(ui.can_start_here(pane));
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        std::fs::rename(&roots.a, roots.base.join("moved")).unwrap();
        std::fs::rename(&roots.b, &roots.a).unwrap();
        // No owner refresh between painting Start here and activating it.
        ui.activate_control(Control::StartHere(pane));
        pump(&mut ui, &mut browser, |ui| {
            ui.notice.contains("checkout changed")
        });
        assert_eq!(ui.layout.focused, pane);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        ui.snapshot.agent_root_id = super::super::super::files::root_id(&roots.a);
        assert!(!ui.can_start_here(pane));
    }

    #[test]
    fn send_review_uses_actual_agent_root_after_resume_and_preserves_draft_on_denial() {
        let roots = Roots::new();
        let (mut ui, _) = fixture(&roots);
        let git = std::env::var_os("AW_GIT")
            .map(PathBuf::from)
            .expect("pinned shell AW_GIT");
        let status = std::process::Command::new(&git)
            .args(["init", "--quiet"])
            .arg(&roots.a)
            .status()
            .unwrap();
        assert!(status.success());
        let repo = aw_git::Repository::discover(&git, &roots.a).unwrap();
        let change = repo
            .status()
            .unwrap()
            .changes
            .into_iter()
            .find(|change| change.path.label() == "src/lib.rs")
            .unwrap();
        let review = repo.review(&change).unwrap();
        let row = review
            .lines
            .iter()
            .position(|line| line.text.contains("ALPHA"))
            .unwrap();
        let comment = review.comment(row, "Review this exact root").unwrap();
        let id = review.id.clone();
        ui.git
            .reviews
            .insert(id.clone(), git::ReviewEntry::Local(Arc::new(review), None));
        ui.git.comments.insert(id.clone(), vec![comment]);
        ui.open(Target::Diff { review: id.clone() });
        ui.snapshot.agent_root = Some(roots.b.clone()); // Resume changed the Agent; human launch root remains Alpha.
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        assert!(!ui.send_review_feedback());
        assert!(ui.notice.contains("another checkout"));
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        ui.root = roots.b.clone();
        ui.snapshot.agent_root = Some(roots.a.clone()); // inverse proves no launch-root denial.
        assert!(ui.send_review_feedback());
        assert!(ui.draft.text().contains("Review this exact root"));
        assert!(ui.snapshot.pending_prompt.is_empty());
    }
}
