//! Capture the launch boundary before confirmation, not when the worker runs.
use super::*;
use aw::config::{ShellStartup, TerminalDirectory, TerminalTarget};

struct Launch {
    root: git_views::TerminalRoot,
    shell: terminals::Shell,
    owner: String,
}

pub(super) struct Confirmation {
    launch: Launch,
    session: Option<String>,
    branch: Option<String>,
    pub(super) visible: bool,
}

impl Confirmation {
    fn question(&self) -> String {
        #[cfg(unix)]
        if let terminals::Shell::Ssh(launch) = &self.launch.shell {
            return launch.confirmation();
        }
        let shell = match &self.launch.shell {
            terminals::Shell::Local {
                path: Some(path), ..
            } => path.display().to_string(),
            _ => "Auto (user shell)".into(),
        };
        format!(
            "Open a host terminal?\n\n\
             This shell runs outside any session sandbox with your full host permissions. \
             Agent tools are unchanged.\n\nShell: {shell:?}\nDirectory: {:?}\n\n\
             Y  Open host terminal     Esc  Cancel",
            self.launch.root.path
        )
    }

    pub(super) fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        warning: ratatui::style::Color,
    ) {
        let mut body = area.inner(ratatui::layout::Margin::new(2, 1));
        let lines = wrap(&self.question(), body.width.max(1));
        self.visible = body.width >= 20 && lines.len() <= usize::from(body.height);
        if !self.visible {
            frame.render_widget(Paragraph::new("Enlarge to confirm · Esc cancels"), area);
            return;
        }
        body.y += (body.height - lines.len() as u16) / 2;
        body.height = lines.len() as u16;
        frame.render_widget(
            Paragraph::new(lines.join("\n")).style(Style::default().fg(warning)),
            body,
        );
    }
}

impl Ui {
    // The menu and confirmation use the same in-memory selection. Only the
    // background launch revalidates the profile or repository and starts I/O.
    fn terminal_plan(&self, verb: &str) -> std::result::Result<Launch, String> {
        let mut prefs = self.ui_config.terminal;
        match verb {
            "terminal-start-session" => prefs.target = TerminalTarget::Session,
            "terminal-start-host" => prefs.target = TerminalTarget::Host,
            "terminal-start-clean" => {
                prefs.target = TerminalTarget::Session;
                prefs.startup = ShellStartup::Clean;
            }
            "terminal-start" => (),
            _ => return Err("Unknown terminal action".into()),
        }
        let shell = self
            .execution
            .select(
                prefs,
                &self.ui_config,
                self.snapshot.agent_root.as_deref(),
                &self.snapshot.working_directory,
            )
            .map_err(|e| e.to_string())?;
        let root = self.terminal_root(
            shell.uses_local_directory() && prefs.directory == TerminalDirectory::SelectedGit,
        )?;
        Ok(Launch {
            root,
            shell,
            owner: self.snapshot.actor.clone(),
        })
    }

    pub(super) fn terminal_hint(&self, verb: &str) -> String {
        let launch = match self.terminal_plan(verb) {
            Err(reason) => return reason,
            Ok(launch) => launch,
        };
        match launch.shell {
            terminals::Shell::Local { .. } => format!(
                "Host · {}",
                aw_workspace::editor::display(&launch.root.path.display().to_string())
            ),
            #[cfg(target_os = "linux")]
            terminals::Shell::Sandbox { .. } => "Sandbox · bash · /workspace".into(),
            #[cfg(unix)]
            terminals::Shell::Ssh(plan) => plan.label(),
        }
    }

    pub(super) fn request_terminal(&mut self, verb: &str) -> bool {
        if self.terminal_pending
            || self.terminal_confirmation.is_some()
            || self.snapshot.busy
            || self.snapshot.state_pending
        {
            self.notice =
                "Wait for the pending operation to settle before launching a terminal.".into();
            return false;
        }
        let launch = match self.terminal_plan(verb) {
            Ok(launch) => launch,
            Err(error) => {
                self.notice = error;
                return false;
            }
        };
        if launch.shell.needs_confirmation() {
            self.terminal_confirmation = Some(Confirmation {
                launch,
                session: self.snapshot.session.clone(),
                branch: self.snapshot.branch_id.clone(),
                visible: false,
            });
            return true;
        }
        self.launch_terminal(launch)
    }

    pub(super) fn confirm_terminal_key(&mut self, key: KeyEvent) {
        let Some(confirm) = self.terminal_confirmation.as_ref() else {
            return;
        };
        if key.code == KeyCode::Esc || key.code == KeyCode::Char('n') {
            self.terminal_confirmation = None;
            self.notice = "Terminal launch cancelled".into();
            return;
        }
        if !confirm.visible
            || key.kind != KeyEventKind::Press
            || !matches!(key.code, KeyCode::Char('y' | 'Y'))
            || !(key.modifiers - KeyModifiers::SHIFT).is_empty()
        {
            return;
        }
        let confirm = self.terminal_confirmation.take().unwrap();
        if self.snapshot.busy
            || self.snapshot.state_pending
            || self.snapshot.actor != confirm.launch.owner
            || self.snapshot.session != confirm.session
            || self.snapshot.branch_id != confirm.branch
        {
            self.notice = "Session changed or busy. Request a new terminal explicitly.".into();
            return;
        }
        self.launch_terminal(confirm.launch);
    }

    fn launch_terminal(&mut self, launch: Launch) -> bool {
        let Some(pool) = self.terminal_pool.clone() else {
            self.notice = "Terminal service not attached".into();
            return false;
        };
        self.notice = "Starting terminal… Agent binding unchanged".into();
        self.terminal_pending = true;
        let out = self.background_tx.clone();
        let panic_out = out.clone();
        if let Err(error) = self.background.try_submit_with_panic(
            "terminal",
            move || {
                let result = launch.root.launch(pool, launch.shell, launch.owner);
                let _ = out.blocking_send(UiBackgroundResult::Terminal(result));
            },
            move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::Terminal(Err(
                    "terminal launch background job panicked; retry explicitly".into(),
                )));
            },
        ) {
            self.terminal_pending = false;
            self.notice = error.to_string();
            return false;
        }
        true
    }
}
