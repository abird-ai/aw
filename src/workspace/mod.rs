//! Optional native workspace frontend. One owner thread uses the existing SDK;
//! neither a layout operation nor a read-only file view invokes a model.
mod agent_view;
mod background;
mod branch_view;
pub(super) mod files;
pub(super) mod git;
#[cfg(unix)]
pub(super) mod native_dock;
mod owner;
mod palette;
mod persistence;
#[cfg(all(feature = "net", feature = "surfaces"))]
mod remote;
#[cfg(all(feature = "net", feature = "surfaces"))]
pub(crate) use remote::Routes as RemoteRoutes;
mod session_nav;
mod syntax;
mod tab_strip;
mod terminal_control;
pub(super) mod terminals;
mod ui;
mod viewport;

use crate::{
    runtime,
    tui::terminal_session::{Surface, TerminalSession},
    Host,
};
use aw::{Error, Result};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, IsTerminal};

const REMOTE_VIEW_FRESHNESS: std::time::Duration = std::time::Duration::from_secs(15);

pub(super) struct Returned {
    pub host: Host,
    pub draft: String,
    pub quit: bool,
    pub configure_provider: bool,
}

pub(super) fn run(
    mut host: Host,
    initial: Option<String>,
    draft: String,
    view: crate::tui::commands::WorkspaceView,
) -> Result<Returned> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Config(
            "aw workspace open requires a real terminal; use --output-print for redirected output"
                .into(),
        ));
    }
    // Human Files roots remain the capabilities originally opened for this
    // presentation owner, even if Resume selected an Agent bound elsewhere.
    let file_scopes = match host.workspace_file_scopes.take() {
        Some(scopes) => scopes,
        None => files::Scopes::new(host.tools.root.clone())?,
    };
    let root = file_scopes.launch_root().to_owned();
    if host.workspace_launch.is_none()
        && !host.has_persistence()
        && host.tools.execution_site == "local"
        && host.context.working_directory == root
    {
        host.workspace_launch = Some(file_scopes.launch().clone());
    }
    let git_contexts = host
        .workspace_git_contexts
        .take()
        .unwrap_or_else(|| git::Contexts::new(root.clone()));
    let layout_file = host.workspace_layout_file.clone();
    let saved_layout_in_memory = host.workspace_state.take();
    let should_load_layout = saved_layout_in_memory.is_none() && layout_file.is_some();
    let layout = saved_layout_in_memory.unwrap_or_default();
    layout
        .validate()
        .map_err(|e| Error::Config(e.to_string()))?;
    let background = background::Executor::new()?;
    let mut browser = files::Browser::new(background.clone());
    let terminals = host
        .workspace_terminals
        .get_or_insert_with(terminals::Pool::new)
        .clone();
    let execution = terminals::Execution::capture(&host)?;
    let ui_config = host.ui.clone();
    let watch = host.file_config.workspace_watch.clone();
    #[cfg(all(feature = "net", feature = "surfaces"))]
    let remote_catalog = host
        .workspace_remote_router
        .as_ref()
        .map(|router| remote::Catalog::new(router.clone()));
    let worker = owner::Worker::start(host)?;
    // This is the same live host, moved while idle from the inline presentation.
    // A request remains in this owner thread throughout changes to its views.
    let ui = ui::Ui::new_with_background(
        layout,
        draft,
        layout_file,
        root,
        worker.projection.snapshot(),
        ui_config,
        background,
        file_scopes,
        git_contexts,
    )
    .map(|mut ui| {
        ui.center.watch = watch;
        ui.attach_terminals(terminals, execution);
        #[cfg(all(feature = "net", feature = "surfaces"))]
        {
            ui.remote_catalog = remote_catalog;
        }
        ui.show_view(view);
        if should_load_layout {
            ui.schedule_initial_layout_load();
        }
        ui
    });
    let result = (|| -> Result<(ui::Ui, ui::Exit)> {
        let ui = ui?;
        let _session = TerminalSession::enter(Surface::Alternate { mouse: true })?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        let result = runtime()?.block_on(ui::event_loop(
            ui,
            &mut terminal,
            &worker,
            &mut browser,
            initial,
        ))?;
        #[cfg(unix)]
        if result.1 != ui::Exit::Quit {
            // Dropping EventStream wakes crossterm's edge-triggered poller.
            // Service that wake before the next presenter paints: a simultaneous
            // stdin edge can otherwise be missed until another key arrives.
            // poll leaves any queued input for the next reader.
            crossterm::event::poll(std::time::Duration::ZERO)?;
        }
        Ok(result)
    })();
    // Above scope has restored the physical terminal. Await cooperative owner
    // settlement outside the UI runtime, on both success and error paths.
    let mut host = worker.finish()?;
    match result {
        Ok((ui, exit)) => {
            if ui.ui_config != host.ui {
                host.apply_ui(ui.ui_config.clone())?;
            }
            if exit == ui::Exit::Quit {
                if let Some(pool) = &host.workspace_terminals {
                    pool.shutdown();
                }
            }
            host.workspace_state = Some(ui.layout);
            host.workspace_file_scopes = Some(ui.file_scopes);
            host.workspace_git_contexts = Some(ui.git.contexts);
            Ok(Returned {
                host,
                draft: ui.draft.text().to_owned(),
                quit: exit == ui::Exit::Quit,
                configure_provider: exit == ui::Exit::ConfigureProvider,
            })
        }
        Err(error) => {
            drop(host);
            Err(error)
        }
    }
}
