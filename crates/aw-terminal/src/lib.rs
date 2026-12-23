//! Real local PTYs with bounded screen/scrollback and asynchronous input.
//! Explicit trusted host capability; not a model tool, sandbox or remote server.
//! Spawn on a blocking worker. Hidden views do not stop output draining.
#[cfg(target_os = "linux")]
mod adoption;
#[cfg(target_os = "linux")]
mod checkpoint;
mod driver;
#[cfg(target_os = "linux")]
pub use adoption::{Adoption, EscrowIdentity};
mod filter;
mod input;
#[cfg(target_os = "linux")]
pub use checkpoint::{Checkpoint, Replayed, MAX_CHECKPOINT_BYTES, MAX_CHECKPOINT_WIRE_BYTES};
pub use input::{encode_key, encode_paste, Key, Modifiers};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use std::os::fd::OwnedFd;
#[cfg(target_os = "linux")]
use std::sync::atomic::AtomicU64;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, Error>;
pub const MAX_INPUT: usize = 128 * 1024;
pub const MAX_PASTE: usize = 64 * 1024;
pub const SCROLLBACK: usize = 1000;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("terminal I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("terminal unavailable: {0}")]
    Unavailable(&'static str),
    #[error("terminal input queue full; input was not accepted")]
    Full,
    #[error("terminal request failed: {0}")]
    Backend(String),
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Running,
    Stopping,
    Exited(u32),
    Failed,
    /// This source has relinquished PTY I/O and termination custody.
    #[cfg(target_os = "linux")]
    Released,
    #[cfg(target_os = "linux")]
    ExitedUnknown,
    #[cfg(target_os = "linux")]
    Signalled(i32),
}

impl Status {
    /// True only for observed process exit, including a nonchild whose exit
    /// code is unavailable. Failed/Released never prove child termination.
    pub fn exited(self) -> bool {
        match self {
            Self::Exited(_) => true,
            #[cfg(target_os = "linux")]
            Self::ExitedUnknown | Self::Signalled(_) => true,
            _ => false,
        }
    }
}

/// Local source-worker facts, not broker authentication or activation authority.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceRelease {
    Retained,
    Pending(u64),
    Released(u64),
}

/// Minted only after the source reader has joined and all source PTY FDs
/// have closed. The authenticated native owner protocol must bind this fact
/// to its exact recipient/transaction; this is not a wire bearer grant.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct SourceReleaseReceipt {
    terminal_id: String,
    epoch: u64,
}
#[cfg(target_os = "linux")]
impl SourceReleaseReceipt {
    pub fn terminal_id(&self) -> &str {
        &self.terminal_id
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// Dropping a pending receipt cannot cancel an admitted release. Inspect
/// the exact source epoch after ACK loss; never resume or repeat input.
#[cfg(target_os = "linux")]
#[must_use = "release is admitted; await the receipt or inspect the source epoch"]
pub struct PendingSourceRelease {
    receipt: mpsc::Receiver<Result<SourceReleaseReceipt>>,
}
#[cfg(target_os = "linux")]
impl PendingSourceRelease {
    pub fn wait(self, timeout: Duration) -> Result<SourceReleaseReceipt> {
        self.receipt
            .recv_timeout(timeout.min(Duration::from_secs(5)))
            .map_err(|_| {
                Error::Unavailable("PTY source release UNKNOWN; inspect source epoch, never replay")
            })?
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Cell {
    pub text: String,
    pub wide: bool,
    pub continuation: bool,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub root: PathBuf,
    pub owner: String,
    pub site: String,
    pub version: u64,
    pub rows: u16,
    pub cols: u16,
    pub cells: Vec<Cell>,
    pub cursor: (u16, u16),
    pub cursor_visible: bool,
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
    pub scrollback: usize,
    pub status: Status,
    pub notice: String,
    pub pending_input: usize,
}

/// Explicit process launch capability. Only trusted hosts may construct it.
/// Values are not serialized into layout state or model context.
pub struct Options {
    pub root: PathBuf,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub owner: String,
    pub site: String,
    pub rows: u16,
    pub cols: u16,
}
impl Options {
    /// Run the selected executable directly, without interpreter-specific flags.
    pub fn new(
        root: impl Into<PathBuf>,
        program: impl Into<PathBuf>,
        owner: impl Into<String>,
    ) -> Self {
        Self {
            root: root.into(),
            program: program.into(),
            args: Vec::new(),
            owner: owner.into(),
            site: "local".into(),
            rows: 24,
            cols: 80,
        }
    }

    pub fn bash(
        root: impl Into<PathBuf>,
        program: impl Into<PathBuf>,
        owner: impl Into<String>,
    ) -> Self {
        Self {
            args: vec!["--noprofile".into(), "--norc".into(), "-i".into()],
            ..Self::new(root, program, owner)
        }
    }
}
#[cfg(target_os = "linux")]
type ReleasePublisher = Box<dyn FnOnce(&SourceReleaseReceipt) -> Result<()> + Send>;
type Notify = Arc<dyn Fn() + Send + Sync>;
#[derive(Default)]
pub(crate) struct Replies {
    pub bytes: Vec<u8>,
}
impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if self.bytes.len() > 1024 || i2.is_some() {
            return;
        }
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        let reply = match (i1, c, first) {
            (None, 'n', 6) => {
                let (r, c) = screen.cursor_position();
                format!("\x1b[{};{}R", r + 1, c + 1)
            }
            (None, 'n', 5) => "\x1b[0n".into(),
            (None, 'c', 0) => "\x1b[?1;2c".into(),
            (Some(b'>'), 'c', 0) => "\x1b[>0;1;0c".into(),
            _ => return,
        };
        self.bytes.extend_from_slice(reply.as_bytes());
    }
}
pub(crate) struct State {
    pub parser: vt100::Parser<Replies>,
    pub version: u64,
    pub status: Status,
    pub notice: String,
    #[cfg(target_os = "linux")]
    pub quiescing: bool,
    #[cfg(target_os = "linux")]
    pub quiesce_epoch: u64,
    #[cfg(target_os = "linux")]
    pub journal: checkpoint::Journal,
    #[cfg(target_os = "linux")]
    pub checkpoint_filter: filter::Filter,
    #[cfg(target_os = "linux")]
    pub source_release: SourceRelease,
}
pub(crate) struct Shared {
    pub state: Mutex<State>,
    pub stop: AtomicBool,
    pub pending: AtomicUsize,
    pub notify: Notify,
    #[cfg(target_os = "linux")]
    pub reader_pause_requested: AtomicBool,
    #[cfg(target_os = "linux")]
    pub reader_epoch: AtomicU64,
    #[cfg(target_os = "linux")]
    pub reader_retired: AtomicBool,
}
pub(crate) enum Message {
    Input(Vec<u8>),
    Resize(u16, u16),
    #[cfg(target_os = "linux")]
    Quiesce {
        epoch: u64,
        reply: mpsc::SyncSender<Result<()>>,
    },
    #[cfg(target_os = "linux")]
    Stage {
        epoch: u64,
        reply: mpsc::SyncSender<Result<(OwnedFd, OwnedFd)>>,
    },
    #[cfg(target_os = "linux")]
    Release {
        epoch: u64,
        terminal_id: String,
        reply: mpsc::SyncSender<Result<SourceReleaseReceipt>>,
        publish: Option<ReleasePublisher>,
    },
    Stop,
}
/// One terminal resource. Multiple `Arc<Terminal>` views refer to the SAME PTY.
/// The UI host arbitrates which view may input/resize (one active local view).
pub struct Terminal {
    pub id: String,
    pub root: PathBuf,
    pub owner: String,
    pub site: String,
    shared: Arc<Shared>,
    tx: mpsc::SyncSender<Message>,
}
enum Launch {
    Program(CommandBuilder),
    #[cfg(target_os = "linux")]
    Prepared(std::process::Command),
}

impl Terminal {
    pub fn spawn(options: Options, notify: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        Self::spawn_program(options, false, Arc::new(notify))
    }

    /// Explicit human shell: additional ordinary login and XDG settings only.
    pub fn spawn_user_shell(
        options: Options,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        Self::spawn_program(options, true, Arc::new(notify))
    }

    fn spawn_program(mut options: Options, user_shell: bool, notify: Notify) -> Result<Self> {
        valid_size(options.rows, options.cols)?;
        let root = options.root.canonicalize()?;
        let program = options.program.canonicalize()?;
        if !root.is_dir() || !program.is_file() || !options.program.is_absolute() {
            return Err(Error::Unavailable(
                "an absolute trusted shell/program and real directory are required",
            ));
        }
        let mut command = CommandBuilder::new(&program);
        command.args(&options.args);
        command.cwd(&root);
        command.env_clear();
        for key in ["PATH", "HOME", "LANG", "LC_CTYPE"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        if user_shell {
            for key in [
                "USER",
                "LOGNAME",
                "TZ",
                "LANGUAGE",
                "LC_ALL",
                "LC_MESSAGES",
                "LC_TIME",
                "LC_NUMERIC",
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_CACHE_HOME",
                "XDG_STATE_HOME",
                "XDG_DATA_DIRS",
                "XDG_CONFIG_DIRS",
            ] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("SHELL", program.as_os_str());
        // No BASH_ENV/ENV/LD_*/API-token/agent-socket inheritance. The shell still
        // has the user's filesystem/network authority; this is NOT a sandbox.
        options.root = root;
        Self::spawn_inner(options, Launch::Program(command), notify)
    }

    /// Host-prepared, descriptor-pinned command with its own explicit environment.
    /// The display root is the guest path, not a host path to open.
    #[cfg(target_os = "linux")]
    pub fn spawn_prepared(
        command: std::process::Command,
        guest_root: PathBuf,
        owner: String,
        site: String,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        if !guest_root.is_absolute() {
            return Err(Error::Unavailable("invalid guest terminal root"));
        }
        let mut options = Options::new(guest_root, command.get_program(), owner);
        options.site = site;
        Self::spawn_inner(options, Launch::Prepared(command), Arc::new(notify))
    }

    fn spawn_inner(options: Options, launch: Launch, notify: Notify) -> Result<Self> {
        if options.owner.is_empty()
            || options.owner.len() > 128
            || options.site.len() > 128
            || options.args.len() > 32
            || options
                .args
                .iter()
                .any(|s| s.len() > 8192 || s.contains('\0'))
        {
            return Err(Error::Unavailable("invalid terminal metadata/arguments"));
        }
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: options.rows,
                cols: options.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(backend)?;
        // portable-pty supplies the Unix PTY / Windows ConPTY reader/writer pair.
        #[cfg(target_os = "linux")]
        let monitor_fd = aw_platform::pty_poll::duplicate(
            pair.master
                .as_raw_fd()
                .ok_or(Error::Unavailable("native PTY descriptor missing"))?,
        )?;
        let reader = pair.master.try_clone_reader().map_err(backend)?;
        // portable-pty's Unix writer injects newline + VEOF on Drop. A
        // custody release must close without sending any shell input.
        #[cfg(target_os = "linux")]
        let writer: Box<dyn std::io::Write + Send> =
            Box::new(std::fs::File::from(aw_platform::pty_poll::duplicate(
                pair.master
                    .as_raw_fd()
                    .ok_or(Error::Unavailable("native PTY descriptor missing"))?,
            )?));
        #[cfg(not(target_os = "linux"))]
        let writer = pair.master.take_writer().map_err(backend)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                parser: vt100::Parser::new_with_callbacks(
                    options.rows,
                    options.cols,
                    SCROLLBACK,
                    Replies::default(),
                ),
                version: 0,
                status: Status::Running,
                notice: String::new(),
                #[cfg(target_os = "linux")]
                quiescing: false,
                #[cfg(target_os = "linux")]
                quiesce_epoch: 0,
                #[cfg(target_os = "linux")]
                journal: checkpoint::Journal::new(options.rows, options.cols),
                #[cfg(target_os = "linux")]
                checkpoint_filter: filter::Filter::default(),
                #[cfg(target_os = "linux")]
                source_release: SourceRelease::Retained,
            }),
            stop: AtomicBool::new(false),
            pending: AtomicUsize::new(0),
            notify,
            #[cfg(target_os = "linux")]
            reader_pause_requested: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            reader_epoch: AtomicU64::new(0),
            #[cfg(target_os = "linux")]
            reader_retired: AtomicBool::new(false),
        });
        let child = driver::ChildGuard::new(match launch {
            Launch::Program(command) => pair.slave.spawn_command(command).map_err(backend)?,
            #[cfg(target_os = "linux")]
            Launch::Prepared(mut command) => {
                use std::os::fd::AsFd;
                Box::new(aw_platform::pty_poll::spawn_prepared(
                    monitor_fd.as_fd(),
                    &mut command,
                )?)
            }
        });
        drop(pair.slave);
        let (tx, rx) = mpsc::sync_channel(32);
        let state = shared.clone();
        let backend = driver::Backend {
            master: driver::Master::Original(pair.master),
            child: driver::Custodian::Original(child),
            reader,
            writer,
            filter: filter::Filter::default(),
            #[cfg(target_os = "linux")]
            monitor_fd,
        };
        let task = move || driver::run(backend, rx, state);
        std::thread::Builder::new()
            .name("aw-terminal-pty".into())
            .spawn(task)?;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        Ok(Self {
            id: format!(
                "pty_{}_{}_{}",
                std::process::id(),
                epoch,
                NEXT.fetch_add(1, Ordering::Relaxed)
            ),
            root: options.root,
            owner: options.owner,
            site: options.site,
            shared,
            tx,
        })
    }
    pub fn input_modes(&self) -> (bool, bool) {
        let s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            s.parser.screen().application_cursor(),
            s.parser.screen().bracketed_paste(),
        )
    }
    pub fn status(&self) -> Status {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
    }
    /// Queued or in-flight bytes, not evidence of shell execution.
    pub fn pending_input(&self) -> usize {
        self.shared.pending.load(Ordering::Acquire)
    }
    pub fn input(&self, bytes: Vec<u8>) -> Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let guard = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.status != Status::Running {
            return Err(Error::Unavailable("terminal is not running"));
        }
        #[cfg(target_os = "linux")]
        if guard.quiescing {
            return Err(Error::Unavailable(
                "PTY owner is quiescing; input not accepted",
            ));
        }
        let len = bytes.len();
        if len > MAX_PASTE + 32 {
            return Err(Error::Full);
        }
        self.shared
            .pending
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                n.checked_add(len).filter(|n| *n <= MAX_INPUT)
            })
            .map_err(|_| Error::Full)?;
        if self.tx.try_send(Message::Input(bytes)).is_err() {
            self.shared.pending.fetch_sub(len, Ordering::AcqRel);
            return Err(Error::Full);
        }
        drop(guard);
        Ok(())
    }
    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        valid_size(rows, cols)?;
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.status != Status::Running {
            return Err(Error::Unavailable("terminal is not running"));
        }
        #[cfg(target_os = "linux")]
        if state.quiescing {
            return Err(Error::Unavailable(
                "PTY owner is quiescing; resize not accepted",
            ));
        }
        if state.parser.screen().size() == (rows, cols) {
            return Ok(());
        }
        self.tx
            .try_send(Message::Resize(rows, cols))
            .map_err(|_| Error::Full)?;
        Ok(())
    }

    /// Reversible Linux single-reader cutover barrier. Deny new input/resize,
    /// drain prior commands, then await the only PTY reader's pause receipt.
    /// This does NOT release child custody, clone a parser or authorize any
    /// broker to consume escrowed FDs.
    #[cfg(target_os = "linux")]
    pub fn quiesce(&self, timeout: Duration) -> Result<Quiesced<'_>> {
        let (tx, rx) = mpsc::sync_channel(1);
        let epoch;
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.status != Status::Running || self.shared.stop.load(Ordering::Acquire) {
                return Err(Error::Unavailable("terminal no longer running"));
            }
            if state.quiescing {
                return Err(Error::Unavailable("PTY reader quiescence already pending"));
            }
            epoch = state
                .quiesce_epoch
                .checked_add(1)
                .ok_or(Error::Unavailable("PTY reader generation exhausted"))?;
            state.quiesce_epoch = epoch;
            state.quiescing = true;
            if self
                .tx
                .try_send(Message::Quiesce { epoch, reply: tx })
                .is_err()
            {
                state.quiescing = false;
                return Err(Error::Full);
            }
        }
        let response = rx.recv_timeout(timeout.min(Duration::from_secs(5)));
        match response {
            Ok(Ok(())) => Ok(Quiesced {
                terminal: self,
                epoch,
                staged: false,
            }),
            _ => {
                self.release_quiescence(epoch);
                Err(Error::Unavailable(
                    "PTY quiescence unconfirmed; original reader resumed",
                ))
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn release_quiescence(&self, epoch: u64) {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.quiescing
            && state.quiesce_epoch == epoch
            && state.source_release == SourceRelease::Retained
        {
            state.quiescing = false;
            self.shared
                .reader_pause_requested
                .store(false, Ordering::Release);
        }
    }
    pub fn terminate(&self) {
        #[cfg(target_os = "linux")]
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(target_os = "linux")]
        if state.source_release != SourceRelease::Retained {
            return;
        }
        self.shared.stop.store(true, Ordering::Release);
        let _ = self.tx.try_send(Message::Stop);
    }

    #[cfg(target_os = "linux")]
    pub fn source_release(&self) -> SourceRelease {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .source_release
    }
    pub fn snapshot(&self, scrollback: usize) -> Snapshot {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        self.snapshot_locked(&mut state, scrollback)
    }
    /// Skip cell projection for an unchanged display at the same scrollback.
    /// Input drain is independent of the display version; use `pending_input`.
    pub fn snapshot_if_changed(
        &self,
        scrollback: usize,
        previous: Option<u64>,
    ) -> Option<Snapshot> {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        (previous != Some(state.version)).then(|| self.snapshot_locked(&mut state, scrollback))
    }
    fn snapshot_locked(&self, state: &mut State, scrollback: usize) -> Snapshot {
        state
            .parser
            .screen_mut()
            .set_scrollback(scrollback.min(SCROLLBACK));
        let s = state.parser.screen();
        let (rows, cols) = s.size();
        let mut cells = Vec::with_capacity(usize::from(rows) * usize::from(cols));
        for row in 0..rows {
            for col in 0..cols {
                if let Some(cell) = s.cell(row, col) {
                    cells.push(Cell {
                        text: cell.contents().to_owned(),
                        wide: cell.is_wide(),
                        continuation: cell.is_wide_continuation(),
                        fg: color(cell.fgcolor()),
                        bg: color(cell.bgcolor()),
                        bold: cell.bold(),
                        dim: cell.dim(),
                        italic: cell.italic(),
                        underline: cell.underline(),
                        inverse: cell.inverse(),
                    });
                }
            }
        }
        let result = Snapshot {
            id: self.id.clone(),
            root: self.root.clone(),
            owner: self.owner.clone(),
            site: self.site.clone(),
            version: state.version,
            rows,
            cols,
            cells,
            cursor: s.cursor_position(),
            cursor_visible: !s.hide_cursor() && s.scrollback() == 0,
            application_cursor: s.application_cursor(),
            bracketed_paste: s.bracketed_paste(),
            alternate_screen: s.alternate_screen(),
            scrollback: s.scrollback(),
            status: state.status,
            notice: state.notice.clone(),
            pending_input: self.pending_input(),
        };
        state.parser.screen_mut().set_scrollback(0);
        result
    }
}
/// Exclusive source-reader pause. Drop resumes the original driver while
/// custody is retained; it cannot roll back an admitted source release.
/// A recipient has no authority simply because this guard exists.
#[cfg(target_os = "linux")]
#[must_use = "dropping the reader gate resumes the original owner"]
pub struct Quiesced<'a> {
    terminal: &'a Terminal,
    epoch: u64,
    staged: bool,
}
#[cfg(target_os = "linux")]
impl<'owner> Quiesced<'owner> {
    fn still_exclusive(&self) -> bool {
        let state = self
            .terminal
            .shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        state.quiescing
            && state.quiesce_epoch == self.epoch
            && state.status == Status::Running
            && state.source_release == SourceRelease::Retained
            && !self.terminal.shared.stop.load(Ordering::Acquire)
            && self.terminal.pending_input() == 0
            && self
                .terminal
                .shared
                .reader_pause_requested
                .load(Ordering::Acquire)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.terminal.snapshot(0)
    }
    /// Memory-only bounded parser-state checkpoint; not an adoption or
    /// permission to release the original PTY/child. Drop still rolls back.
    pub fn checkpoint(&self) -> Result<Checkpoint> {
        let state = self
            .terminal
            .shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !state.quiescing
            || state.quiesce_epoch != self.epoch
            || state.status != Status::Running
            || self.terminal.shared.stop.load(Ordering::Acquire)
            || self.terminal.pending_input() != 0
            || !self
                .terminal
                .shared
                .reader_pause_requested
                .load(Ordering::Acquire)
        {
            return Err(Error::Unavailable(
                "source PTY not in acknowledged quiescence",
            ));
        }
        state.journal.checkpoint(
            &self.terminal.id,
            &self.terminal.root,
            &self.terminal.owner,
            &self.terminal.site,
            self.epoch,
            &state.checkpoint_filter,
        )
    }

    /// Prepare a single atomic PTY-master/pidfd escrow while the original
    /// output reader is actually paused. Staging is NOT a migration commit.
    /// Before explicit source release, dropping this guard resumes the source.
    /// Receiver authentication and activation remain independent requirements.
    pub fn stage<'stage>(&'stage mut self) -> Result<Staged<'stage, 'owner>> {
        if self.staged {
            return Err(Error::Unavailable(
                "PTY escrow already staged for this generation",
            ));
        }
        let checkpoint = self.checkpoint()?;
        let (sender, receiver) = mpsc::sync_channel(1);
        self.terminal
            .tx
            .try_send(Message::Stage {
                epoch: self.epoch,
                reply: sender,
            })
            .map_err(|_| Error::Full)?;
        let (master, pidfd) = receiver
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| Error::Unavailable("PTY kernel escrow unavailable; source retained"))??;
        // One stage per reader-pause generation; no implicit second attempt
        // on an unknown SCM_RIGHTS transport outcome.
        self.staged = true;
        Ok(Staged {
            gate: self,
            checkpoint,
            master,
            pidfd,
            sent: false,
            transmitted: false,
        })
    }
}

/// Sender-held escrow from one exact original PTY and child. The duplicated
/// file descriptors carry no Agent/Source/Tool authority. Original custody
/// remains armed until explicit trusted source release; this type supplies
/// neither recipient authentication nor broker activation.
#[cfg(target_os = "linux")]
pub struct Staged<'stage, 'owner> {
    gate: &'stage Quiesced<'owner>,
    checkpoint: Checkpoint,
    master: OwnedFd,
    pidfd: OwnedFd,
    sent: bool,
    transmitted: bool,
}
#[cfg(target_os = "linux")]
impl Staged<'_, '_> {
    pub fn checkpoint(&self) -> &Checkpoint {
        &self.checkpoint
    }

    /// Stage an atomic pair; no destination may read/write until it has
    /// received a separate release receipt from the original owner.
    pub fn send_once(
        &mut self,
        socket: &std::os::unix::net::UnixStream,
        proof: &[u8; 32],
    ) -> Result<()> {
        use std::os::fd::AsFd;
        if self.sent {
            return Err(Error::Unavailable("PTY escrow cannot be sent twice"));
        }
        if !self.gate.still_exclusive() || self.child_exited()? {
            return Err(Error::Unavailable(
                "PTY escrow source no longer has exclusive live reader custody",
            ));
        }
        self.sent = true; // even an unknown/short send cannot be retried
        aw_platform::fd_transfer::send_pair(
            socket,
            self.master.as_fd(),
            self.pidfd.as_fd(),
            proof,
        )?;
        self.transmitted = true;
        Ok(())
    }

    /// Irreversible, trusted-native source primitive. Caller must first
    /// authenticate the exact recipient's readiness and commit its owner
    /// intent. Not a broker/CLI authorization; a kernel send alone is not
    /// recipient readiness. No destination activation is performed here.
    ///
    /// After queue admission, timeout/ACK loss is UNKNOWN: inspect
    /// Terminal::source_release, never retry or resume the old reader.
    pub fn release_source(self) -> Result<PendingSourceRelease> {
        self.release_with_publisher(None)
    }

    /// Trusted host publication runs on the releasing worker after descriptor
    /// closure and guard disarm, even if the caller loses its ACK. Failure is
    /// UNKNOWN; it never restores source custody or authorizes activation.
    pub fn release_source_and_publish(
        self,
        publish: impl FnOnce(&SourceReleaseReceipt) -> Result<()> + Send + 'static,
    ) -> Result<PendingSourceRelease> {
        self.release_with_publisher(Some(Box::new(publish)))
    }

    fn release_with_publisher(
        self,
        publish: Option<ReleasePublisher>,
    ) -> Result<PendingSourceRelease> {
        if !self.transmitted {
            return Err(Error::Unavailable(
                "PTY escrow has no confirmed kernel send",
            ));
        }
        let Self {
            gate,
            master,
            pidfd,
            ..
        } = self;
        // Sender-held escrow duplicates must close before a release receipt.
        drop(master);
        drop(pidfd);
        let (reply, receipt) = mpsc::sync_channel(1);
        {
            let mut state = gate
                .terminal
                .shared
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !state.quiescing
                || state.quiesce_epoch != gate.epoch
                || state.source_release != SourceRelease::Retained
                || state.status != Status::Running
                || gate.terminal.shared.stop.load(Ordering::Acquire)
                || gate.terminal.pending_input() != 0
                || !gate
                    .terminal
                    .shared
                    .reader_pause_requested
                    .load(Ordering::Acquire)
            {
                return Err(Error::Unavailable("PTY source release was revoked"));
            }
            state.source_release = SourceRelease::Pending(gate.epoch);
            if gate
                .terminal
                .tx
                .try_send(Message::Release {
                    epoch: gate.epoch,
                    terminal_id: gate.terminal.id.clone(),
                    reply,
                    publish,
                })
                .is_err()
            {
                state.source_release = SourceRelease::Retained;
                return Err(Error::Full);
            }
        }
        Ok(PendingSourceRelease { receipt })
    }
    /// Kernel identity bound to this original, still-exclusive escrow.
    pub fn identity(&self) -> Result<EscrowIdentity> {
        use std::os::fd::AsFd;
        if !self.gate.still_exclusive() {
            return Err(Error::Unavailable("escrow revoked"));
        }
        Ok(EscrowIdentity {
            child_pid: aw_platform::pid_identity::live_pid(self.pidfd.as_fd())?,
            pty_number: aw_platform::pty_poll::number(self.master.as_fd())?,
        })
    }
    pub fn child_exited(&self) -> Result<bool> {
        use std::os::fd::AsFd;
        aw_platform::pid_identity::exited(self.pidfd.as_fd()).map_err(Error::Io)
    }
}
#[cfg(target_os = "linux")]
impl Drop for Quiesced<'_> {
    fn drop(&mut self) {
        self.terminal.release_quiescence(self.epoch);
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        self.terminate();
    }
}
pub fn valid_size(rows: u16, cols: u16) -> Result<()> {
    if !(2..=120).contains(&rows) || !(4..=300).contains(&cols) {
        Err(Error::Unavailable(
            "terminal size must be 4–300 columns by 2–120 rows",
        ))
    } else {
        Ok(())
    }
}
fn color(c: vt100::Color) -> Color {
    match c {
        vt100::Color::Default => Color::Default,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn backend(e: impl std::fmt::Display) -> Error {
    Error::Backend(e.to_string())
}
pub(crate) fn changed(shared: &Shared, f: impl FnOnce(&mut State)) {
    {
        let mut s = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s);
        s.version = s.version.wrapping_add(1);
    }
    (shared.notify)();
}

#[cfg(test)]
mod handoff_checkpoint_tests {
    #[test]
    fn formatted_screen_replays_visible_cells_but_not_alternate_screen_ownership() {
        let mut origin = vt100::Parser::new(8, 40, 100);
        origin.process(b"\x1b[1;31mcolored text\x1b[0m\x1b[?2004h");
        let formatted = origin.screen().state_formatted();
        let mut receiver = vt100::Parser::new(8, 40, 100);
        receiver.process(&formatted);
        assert_eq!(receiver.screen().contents(), origin.screen().contents());
        assert_eq!(
            receiver.screen().bracketed_paste(),
            origin.screen().bracketed_paste()
        );

        // state_formatted() is a *visible display* reconstruction, not a
        // guaranteed parser checkpoint. The inactive screen, scrollback and
        // any partially received escape sequence need a separate transfer
        // design before migrating an arbitrary running application.
        origin.process(b"\x1b[?1049h\x1b[1;32malternate app\x1b[0m");
        assert!(origin.screen().alternate_screen());
        let mut fresh = vt100::Parser::new(8, 40, 100);
        fresh.process(&origin.screen().state_formatted());
        assert_eq!(fresh.screen().contents(), origin.screen().contents());
        assert!(!fresh.screen().alternate_screen());
    }
}
