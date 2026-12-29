//! Line-oriented Agent. No viewport, cursor-position queries or history replay.
use super::{
    inline::{prompt_event, ComposerContext, ReadOutcome, StreamOutcome},
    terminal_session::{Surface, TerminalSession},
};
use aw::{config::UiConfig, presentation::safe_text, Error, Result};
use aw_editor::Editor;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    io::{self, Write},
    sync::mpsc,
    time::{Duration, SystemTime},
};
use unicode_width::UnicodeWidthStr;

pub struct Presenter {
    // Keep line discipline and bracketed paste stable through preflight and
    // settlement. A cooked gap would echo queued bytes and translate Enter.
    _session: TerminalSession,
    pub notice: String,
    started: bool,
}

impl Presenter {
    pub fn enter() -> Result<Self> {
        Ok(Self {
            _session: TerminalSession::enter(Surface::Line)?,
            notice: String::new(),
            started: false,
        })
    }

    fn start(&mut self, context: &ComposerContext<'_>) -> Result<()> {
        if !self.started {
            write!(
                io::stdout(),
                "aw · compat · {} · tools {}\r\n",
                echo(context.model),
                echo(context.tools)
            )?;
            self.started = true;
        }
        Ok(())
    }

    pub fn read_prompt(
        &mut self,
        mut editor: Editor,
        context: ComposerContext<'_>,
        ui: UiConfig,
        mut deadline: Option<SystemTime>,
    ) -> Result<Option<ReadOutcome>> {
        self.start(&context)?;
        // Never hold StdoutLock over poll or read: signal cleanup needs stdout.
        let mut out = io::stdout();
        if !self.notice.is_empty() {
            write!(out, "{}\r\n", echo(&std::mem::take(&mut self.notice)))?;
        }
        write!(out, "› {}", echo(editor.text()))?;
        loop {
            out.flush()?;
            let armed = deadline.is_some();
            let Some(event) = prompt_event(&mut deadline)? else {
                write!(out, "\r\n")?;
                return Ok(None);
            };
            if armed {
                write!(
                    out,
                    "\r\nRetry wake cancelled · wait still saved.\r\n› {}",
                    echo(editor.text())
                )?;
            }
            match edit(&mut editor, event, &mut out)? {
                Input::Enter
                    if matches!(editor.text().trim_end(), "/settings" | "/connections") =>
                {
                    write!(
                        out,
                        "\r\nCompat · /model, /profile, /theme or /tui fullscreen for interactive settings.\r\n› "
                    )?;
                    editor.clear();
                }
                Input::Enter => {
                    write!(out, "\r\n")?;
                    return Ok(Some(ReadOutcome::Submit {
                        text: editor.text().to_owned(),
                        ui,
                    }));
                }
                Input::Quit => {
                    write!(out, "\r\n")?;
                    return Ok(Some(ReadOutcome::Quit { ui }));
                }
                Input::Cancel => {
                    editor.clear();
                    write!(out, "\r\n› ")?;
                }
                Input::Edit => {}
            }
        }
    }

    pub fn stream_turn<F>(
        &mut self,
        publisher: Option<super::live_input::Publisher>,
        context: ComposerContext<'_>,
        ui: UiConfig,
        worker: F,
    ) -> Result<StreamOutcome>
    where
        F: FnOnce(
                mpsc::Sender<aw::AgentEvent>,
                aw::CancellationToken,
            ) -> Result<aw::conversation::Turn>
            + Send,
    {
        self.start(&context)?;
        let mut draft = Editor::default();
        let (tx, rx) = mpsc::channel();
        let cancel = aw::CancellationToken::new();
        let token = cancel.clone();
        let mut out = io::stdout();
        let turn = std::thread::scope(|scope| -> Result<_> {
            let handle = scope.spawn(move || worker(tx, token));
            let mut publication = super::live_input::Publication::default();
            while !handle.is_finished() || publication.pending() {
                if let Some(message) = publication.poll(&mut draft) {
                    write!(out, "· {}\r\n", echo(&message))?;
                    out.flush()?;
                }
                if handle.is_finished() && !publication.pending() {
                    break;
                }
                while let Ok(event) = rx.try_recv() {
                    activity(event, &mut out)?;
                }
                if event::poll(Duration::from_millis(30))? {
                    // Never send a second prompt automatically. Echo this draft
                    // once, after the authoritative result, at the next prompt.
                    match edit(&mut draft, event::read()?, &mut io::sink())? {
                        Input::Cancel => cancel.cancel(),
                        Input::Enter => {
                            if let Some(message) = publication.submit(scope, &publisher, &draft) {
                                self.notice.clear();
                                write!(out, "· {message}\r\n")?;
                                out.flush()?;
                            } else {
                                self.notice = "Draft kept · press Enter to send".into();
                            }
                        }
                        _ => {}
                    }
                }
            }
            for event in rx {
                activity(event, &mut out)?;
            }
            handle
                .join()
                .map_err(|_| Error::Storage("turn worker panicked"))
        })?;
        if let Ok(turn) = &turn {
            if !turn.answer.trim().is_empty() {
                write!(
                    out,
                    "• {}\r\n",
                    safe_text(&turn.answer).replace('\n', "\r\n")
                )?;
            }
            if turn.outcome != aw::conversation::Outcome::Completed || turn.answer.trim().is_empty()
            {
                write!(
                    out,
                    "! {:?} · {}\r\n",
                    turn.outcome,
                    echo(turn.error.as_deref().unwrap_or("no complete answer"))
                )?;
            }
        }
        Ok(StreamOutcome { draft, turn, ui })
    }
}

fn activity(event: aw::AgentEvent, out: &mut impl Write) -> Result<()> {
    if let aw::AgentEvent::ToolFinished { record, .. } = event {
        write!(
            out,
            "· {} · {}\r\n",
            echo(&aw::presentation::tool_label(&record)),
            super::agent_chrome::factual_tool_status(&record)
        )?;
    }
    Ok(())
}

enum Input {
    Enter,
    Cancel,
    Quit,
    Edit,
}

fn edit(editor: &mut Editor, event: Event, out: &mut impl Write) -> Result<Input> {
    let text = match event {
        Event::Paste(text) => text.replace("\r\n", "\n").replace('\r', "\n"),
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Enter => return Ok(Input::Enter),
                KeyCode::Char('d') if ctrl && editor.is_empty() => return Ok(Input::Quit),
                KeyCode::Char('c') if ctrl => return Ok(Input::Cancel),
                KeyCode::Char('u') if ctrl => {
                    editor.clear();
                    write!(out, "\r\n› ")?;
                    return Ok(Input::Edit);
                }
                KeyCode::Backspace if !editor.is_empty() => {
                    let width = echo(editor.text()).width();
                    editor.backspace();
                    for _ in echo(editor.text()).width()..width {
                        write!(out, "\x08 \x08")?;
                    }
                    return Ok(Input::Edit);
                }
                KeyCode::Char(c) if !ctrl && !c.is_control() => c.to_string(),
                _ => return Ok(Input::Edit),
            }
        }
        _ => return Ok(Input::Edit),
    };
    if editor.insert(&text).is_ok() {
        write!(out, "{}", echo(&text))?;
    } else {
        write!(
            out,
            "\r\n! Input exceeds 128 KiB · insertion ignored\r\n› {}",
            echo(editor.text())
        )?;
    }
    Ok(Input::Edit)
}

fn echo(text: &str) -> String {
    safe_text(text).replace('\n', " ↵ ").replace('\t', "    ")
}
